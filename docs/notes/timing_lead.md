# The 68000 timing lead at the busy-byte polls (diagnosis)

Date: 2026-12-10.  Base: commit `6d790ae`.  Written from the reference emulator's
behaviour (oracle side, licence wall: this note and its tests are specifications and
measurements; no code under `src/` or `tools/` was changed).

## 0. Answer

The 68000 is not "early" by one constant.  Its time differs from the reference's by the
sum of a handful of per-instruction rules that the game does not apply and the
reference does; all of them are already specified in `docs/hw/timing_spec_2.md` except
two, which this note adds (section 2.9 and 3.8 there).  At the busy-byte polls the lead
is

```
lead(poll) = [ entry-cost phase rule at the frame's VINT, +42..+105 ]
           + [ where the two runs left the VINT wait loop, -91..+84 ]
           + [ opcode costs since the VINT: ADDA.W #imm,An -14, BSET/BCLR #n,Dn -14,
               ADD.L Dn,Dn +14, ADDQ.W #n,An +28, ... ]
           + [ refresh charged at other instructions / skipped by the reference, -84..+14 ]
```

and it is reset at every VINT, because the game waits for the VINT in a spin loop.  Over
the 701 polls of `level1` before frame 414 the lead is -462..+434, median +49, mean
+45.7 (411 of them in 28..133).  The first poll that reads another value (frame 414, line
253) has lead **70 = 140 at the VINT entry (91 entry phase + 49 wait-loop exit) - 42 opcode
costs - 28 refresh**.

The first instruction-time difference since power-on is at **frame 3, line 161, pc
`00028E`** (`move.w #$2700,sr`), lead **-14** (the game 14 mclk *later*): the instruction
before it, `movem.l (a6),d0-d7/a0-a6` at `00028A` (start t = 3,368,736 mclk from power-on),
crosses a refresh deadline, and the reference *skips* that refresh while the game charges
it at `00028E`.  Before the first level-6 interrupt (frame 168) the lead is 0 or +-14 on
every aligned instruction (2,260,067; the only exceptions are 33 records at +154/+168 in
the FIFO-bound copy loop `004E50/004E52` of frame 159, where the alignment pairs
neighbouring iterations); it grows from frame 168, when interrupts, DIVU/MULS and the
sound driver start.

Every source is a rule the reference applies to all instructions of a kind; none is an
artefact of the reference's line-by-line slicing (section 4.6).  The fix is the set of
rules of `docs/hw/timing_spec_2.md` sections 1, 2.1-2.9 and 3.8, applied **together** in
the translator, the platform and the rig (section 5).  Applying the interrupt rule alone
(already tried, "did not help") takes away the largest positive term (+84 mean) and
leaves the negative ones: arithmetically the mean lead at the polls goes from +45.7 to
about -38.7, the game late instead of early, which is why it did not help.

## 1. Method

| step | tool | output |
|---|---|---|
| reference time per instruction | `build/oracle/timing_lead/refemu-time` (`oracle/refemu/main.c` compiled with `-DTIMING_LEAD_TRACE`, `--m68k-time-trace FILE`): one record `{frame, pc, m68k.cycles, refresh deadline}` per instruction, written by the core's execute hook, before the instruction's refresh charge | `ref.npz` |
| game time per instruction | `build/ristar-trace --trace-dump FIFO --trace-cycles` (existing; time = `c->cycles` at `INSN`, after a refresh charged there) | `game.npz` |
| alignment | `tests/timing_lead/tl_align.py`: equal PCs match; a gap is a deferred address (no game record) or a different number of wait-loop iterations | `align_game.npz`: lead per aligned instruction |
| per-instruction split | `tl_decompose.py`: lead change = (reference cost - game cost) + 14 x (refresh charged by one side only) | `decompose_0_413.txt` |
| per-poll split | `tl_pollsplit.py`, `tl_pollstats.py` | `pollsplit.txt` |
| the check | `tests/timing_lead/check_timing_lead.py`, `./dev check-timing-lead` (section 6) | `measured.txt` |

All under `build/work/timing-lead/<movie>/`.  To reproduce (after `./dev build` and
`RISTAR_HEAVY_TARGETS=timing-lead-ref ./dev timing-lead-ref`):

```
./dev -- python3 tests/timing_lead/tl_collect.py --ref-bin build/oracle/timing_lead/refemu-time \
  --game-bin build/ristar-trace --rom rom/ristar.md --movie movies/level1.txt --frames 416 \
  --out build/work/timing-lead/level1 [--held]
./dev -- python3 tests/timing_lead/tl_align.py build/work/timing-lead/level1
cd tests/timing_lead
../../dev -- python3 tl_decompose.py ../../build/work/timing-lead/level1 ../../rom/ristar.md 0 413 30
../../dev -- python3 tl_pollsplit.py ../../build/work/timing-lead/level1 ../../rom/ristar.md 414 > pollsplit.txt
python3 tl_pollstats.py pollsplit.txt 414
../../dev -- python3 tl_window.py ../../build/work/timing-lead/level1 ../../rom/ristar.md T0 T1
```  Times are master clocks (mclk) from power-on
(`frame * 896040 + frame-relative counter`); lead = reference time - game time, so a
positive lead means the game is early.  The reference record is taken before its refresh
charge and the game record after it; the lead adds the reference's 14 mclk when the
reference charged a refresh at that instruction, so both sides mean "start of the
instruction body".

Sizes: level1, 416 frames: reference 5,063,982 instructions, game 5,061,967 records,
4,999,796 aligned.  Collecting both takes 16 s, aligning 2 s.

The z80-held game (`--z80-held`) has the same PC and time as the sound game on every
record up to frame 415 (first difference at index 5,051,664, frame 415, `0C9992`): the
lead is the 68000's and the platform's, not the Z80's.

## 2. The measurement (task item 1)

The poll: `0C99D0 move.w #$100,$A11100` (bus request; the reference runs the Z80 up to this
write's time and stops it), `0C99D8 btst #0,$A11100 / bne` (grant: immediate on both sides),
`0C99E2 tst.b $A01FFF` (the busy byte), `0C99EA` release.  The value read is decided by the
bus-request time, which has the same lead as the poll (+-14).  One other poll site,
`0064EA`, runs once (frame 164) during the Z80 RAM test.

Per-frame poll counts are equal on both sides for every frame before 414 (`level1`: 723
reference, 720 game polls in frames 0..415, differing only in 414: 7 vs 6, and 415).

| | level1, frames 0-413 (701 polls) | options, frames 447-794 (346 polls) |
|---|---|---|
| lead at the poll | min -462, p10 -35, median +49, p90 +119, max +434, mean +45.7 | min -259, p10 -77, median +21, p90 +105, max +217, mean +17.4 |
| lead at that frame's VINT handler entry | 0..175, mean +103.5 | 14..175, mean +97.9 |
| of which entry-cost phase rule | +42..+105, mean +84.4 | +42..+105, mean +77.7 |
| of which wait-loop exit and refresh | -91..+84, mean +19.0 | -77..+77, mean +20.2 |
| opcode costs, VINT entry to poll | -812..+112, mean -44.6 | -210..+126, mean -63.9 |
| DIVU/DIVS, VINT entry to poll | -98..0, mean -2.3 | 0 |
| VDP port / wait loops, VINT entry to poll | -322..+497, mean +7.6 | -322..+189, mean +5.5 |
| refresh placement and skips, VINT entry to poll | -84..+14, mean -18.5 | -70..+14, mean -22.1 |

(`options` diverges from the reference at 414 like every movie, because all eight movies
have the same input until frame 420; its runs re-converge and their per-frame poll counts
agree again in 447..794, which gives a second, independent sample: menu code instead of
the boot sequence.)

How the lead is distributed:
- **Reset every frame, at the VINT.**  The main loop waits for the VINT in
  `006C6C tst.w ($EA08).w / 006C70 bne` (154 mclk per iteration).  Whatever lead the frame
  built up is absorbed there; the lead at the handler's first instruction is the entry
  phase rule (+42..+105) plus where each run left the loop (-91..+84).
- **Drifting within the frame**, in steps of one instruction rule: in `level1` frame 414
  the lead is 140 at the VINT entry, then +14 four times (`add.l dn,dn` at `006598`..`0065C6`),
  +28 (`addq.w #n,an` at `004502`), -14 per `adda.w #n,an` (`004548`, `0C882E`, `0C8844`) and per
  `bset #n,dn` (`00431C`, `00437C`, `0616C8`); the five polls of frame 414 see 154, 126, 98, 84,
  70: between retries of the poll loop the caller passes `adda.w #n,an` (`0C882E`, `0C8844`).
- **Not different in vertical blank or after a bus request**: the polls are in lines
  240..261 (vertical blank, 662 of 701) and 0..80 (39); the grant wait (`0C99D8`) never
  loops on either side.
- **After a DMA or a FIFO-full write** the lead is absorbed like at a wait loop (the CPU
  is held to an absolute slot time on both sides): `move.l (an)+,(an)` and `move.l dn,(an)` to
  the data port show balanced +-126/+-133/+-343 steps.
- **After an interrupt**: each level-6 or level-4 entry adds +42..+105 (section 3, row 1).

## 3. The first instruction-time difference (task item 2)

```
ref#33083 t=3368680 000288 move.w d0,(a2)                 lead 0
ref#33084 t=3368736 00028A movem.l (a6),d0-d7/a0-a6       lead 0   reference: refresh deadline 3369282 passed during the
                                                                    instruction -> deadline moved to 3370178, nothing charged
ref#33085 t=3369660 00028E move.w #$2700,sr                lead -14 game: refresh event due -> 14 mclk charged here
ref#33086 t=3369772 000292 bra.s $000300                   lead -14
```

Frame 3, line 161, 960 mclk into the line (start of `00028E`), instruction count since
power-on 33,085 on both sides (no gap in the alignment before it).  Just before it: a
15-register `movem.l` (924 mclk) that crosses the refresh deadline.  This is the
**refresh-skip rule** (`timing_spec_2.md` 3.8, new).  The next sources appear at:

| source | first occurrence (frame / line / pc) |
|---|---|
| refresh skip after MOVEM.L | 3 / 161 / `00028A` |
| `sub.l an,dn` 8 vs 6 cycles | 3 / 161 / `00034C` |
| interrupt entry phase rule | 168 / 222 / `0004C6` (`move.w #$2500,sr`, the first level-6 acceptance: reference 406, game 308) |
| `add.l dn,dn` 8 vs 6 | 168 / 223 / `0065C2` |
| `bset #n,dn` 10 vs 12 | 169 / 229 / `00444E` |
| `adda.w #n,an` 12 vs 14, `addq.w #n,an` 8 vs 4 | 169 / 231 / `004548`, `004502` |
| `adda.l dn,an` 8 vs 6 | 172 / 129 / `004C00` |
| refresh skip after `lsr.w dn,dn` | 177 / 230 / `004A5E` |
| `andi.l #n,dn` 16 vs 14 | 196 / 177 / `0551AE` |
| DIVU data-dependent (+ refresh skip), MULS 2 cycles | 223 / 20 / `061DD8`, `061DDA` |
| `bclr #n,dn` 12 vs 14 | 227 / 40 / `0C99AC` |
| DIVS data-dependent | 342 / 70 / `055CDE` |

## 4. Every source up to frame 414 (task items 3 and 4)

### 4.1 Table

`level1`, frames 0..413, every aligned step where the reference's cost differs from the
game's (`build/work/timing-lead/level1/decompose_0_413.txt`).  "per occurrence" is
reference minus game in mclk (positive: the game is early).

| # | cause | per occurrence | occurrences | total | evidence / rule |
|---|---|---|---|---|---|
| 1 | interrupt entry: reference 350..413 by E-clock phase, game 308 | +42..+105 | 242 level 6, 484 level 4 | +19,880 and +33,299 | handler always starts at phase 0; direct entries measure exactly +42..+105; `timing_spec_2.md` 1.2-1.3 |
| 2 | `add.l dn,dn` 8 vs 6 cycles | +14 | 33,941 | +475,174 | every occurrence; spec 2.8 |
| 3 | `muls.w dn,dn` (0 < src < 0x8000) | +14 | 9,924 of 9,938 | +138,936 | spec 2.7 (the translator uses the same formula as the rig's core) |
| 4 | `andi.l #n,dn` 16 vs 14 | +14 | 2,008 | +28,154 | spec 2.8 |
| 5 | `adda.l dn,an` 8 vs 6 | +14 | 1,495 | +20,930 | spec 2.8 |
| 6 | `addq.w #n,an` 8 vs 4 | +28 | 200 | +5,600 | spec 2.8 |
| 7 | `add.l an,dn`, `sub.l an,dn` 8 vs 6 | +14 | 36 + 1 | +518 | spec 2.8 |
| 8 | `adda.w #n,an` 12 vs 14 | -14 | 5,021 | -70,294 | spec 2.8 |
| 9 | `bset #n,dn` 10 vs 12, `bclr #n,dn` 12 vs 14 (bit number < 16) | -14 | 598 + 509 | -15,498 | spec 2.9 (new: +2 cycles only for bit numbers 16..31) |
| 10 | `divu.w` data-dependent, game charges the 140-cycle maximum | -70..-154 (-126 x1160, -112 x1085, -140 x837, -98 x689 ...) | 4,834 + 10 | -580,790 | spec 2.1 |
| 11 | `divs.w` data-dependent, game 158 | -56..-140 | 264 | -20,244 | spec 2.2 |
| 12 | refresh skipped by the reference after MOVEM.L, register-count shifts, DIVU/DIVS | -14 (one charge fewer) | 8,129: 4,841 `divu` (`061DD8` 4,834, `0C8A76` 7), 1,318 shifts (`lsr.w` `004A5E` 1,313, `lsl.w` `004A08`/`004A0E` 5), 1,706 `movem.l` at 18 sites, 264 `divs` | about -113,800 | spec 3.8 (new) |
| 13 | refresh charged at another instruction (consequence of a non-zero lead; +-14 that cancel) | +-14 | 592,333 placement differences | rest of the refresh part | not a source |
| 14 | wait loops, VDP FIFO-full holds, DMA freezes | absorb the lead | 9,031 spans | -49,049 + 113,337 + 13,664 | sinks, not sources |

Sum of the cost differences +66,325, refresh part -65,506, net +819 = the lead at the end
of frame 413 (inside the VINT wait loop, where it does not matter).  The identity is exact:
`tl_pollsplit.py` asserts it for every poll.

### 4.2 Arithmetic at the polls

Decisive poll, frame 414 line 253 (reference t = 371,061,998):

```
VINT entry (frame 414)                    +140 = +91 (entry at phase 3: 399 vs 308)
                                                   + 49 (the runs left the 6C6C/6C70 wait
                                                     loop at different points, refresh)
add.l dn,dn  x4 (006598..0065C6)           +56
addq.w #n,an x1 (004502)                   +28
adda.w #n,an x7 (004548 x2, 0C882E x2, 0C8844 x3)  -98
bset #n,dn   x3 (00431C, 00437C, 0616C8)   -42
sub.l dn,dn  x1 (0C879A)                   +14    opcode total -42
refresh placement                          -28
lead at the poll                           +70
```

The documented "28-133 mclk early" range is the bulk of this distribution (411 of 701
polls); the full range is -462..+434, and 150 polls have the game *later*.

### 4.3 What explains the lead, what does not matter

- Explains it: rows 1 (the largest positive term at every poll, +84 mean), 6-9 (the
  opcode steps between the VINT and the polls, -45 mean), 12-13 (-18 mean), and the
  wait-loop exit term, which exists only because rows 1-12 made the two runs enter the
  VINT wait loop at different phases.
- Large in total but not at the polls: rows 2, 3, 10, 11 are in game logic (the `061DB8`
  math routine, frames 223+) that runs before the main loop reaches the VINT wait, where
  the lead is absorbed; they change where the runs leave the wait loop and how long the
  CPU-bound frames take (lag frames), not the poll directly.  They matter for the
  cutscene lag frames (`frame_differences.md` section 2, class C).
- Not a source: the Z80 bus-request handshake (the grant is immediate on both sides; the
  bus-access latency of `timing_spec_2.md` 3.5 is already modelled and matches), VDP DMA
  and FIFO (they absorb), the reference's per-line slicing (4.6).

### 4.4 Rules in `docs/hw` that are not implemented but not visible in these windows

- `timing_spec_2.md` 1.5 (accept the interrupt before a due refresh, charge the refresh at
  the handler's first instruction): `m68k_sync` runs `hw_sync` first.  It changes an entry
  by 14 when both are due; it hides inside row 1/13 here.
- 3.6 (VDP status bits evaluated at the end of the reading instruction): `vdp_read_status`
  uses the start time.  It decides wait loops on the status register (boot and DMA waits);
  not separable from row 14 in these windows.
- 1.7 (delayed raise): not exercised (the game first enables VINT with mask 7).

### 4.5 Real hardware against the reference

- Rows 2, 4-8: the reference's values are the M68000's documented timings for
  register-direct and immediate long forms (`ADD.L Dn,Dn` 8, `ADDA.L` 8, `ADDQ.W #,An` 8,
  `ADDA.W #imm,An` 12); the cycle table the translator inherited is wrong there
  (`timing_spec_2.md` 2.8).  For `ANDI.L #imm,Dn` the reference's 16 differs from the
  User's Manual table (14); docs/hw does not settle which one hardware does.
- Rows 3, 10, 11: data-dependent MULS/DIVU/DIVS are real 68000 behaviour; the reference
  implements the published algorithms (`timing_spec_2.md` 2.6-2.7).
- Row 9: the User's Manual gives BSET/BCHG/BCLR register-destination times as maximums;
  the reference charges 2 cycles less for bit numbers 0..15, the documented reason for
  "maximum value".
- Row 1: autovectored interrupt acknowledge synchronises with the 68000's E clock (one
  E cycle per 10 CPU cycles), so a variable entry cost is real hardware behaviour; the
  reference's 50..59 table is its model of it.
- Row 12: a model, not documented hardware.  The Mega Drive's refresh stalls the 68000
  bus roughly every 128 CPU cycles; the reference charges 2 cycles at the first
  instruction start past the deadline and, after instructions that are long and mostly
  internal or bus-saturated (MOVEM.L, register-count shifts, divides), moves the
  deadline on without a charge.  The reference documents it as a calibration against a
  hardware instruction-timing test.  Matching the reference requires it; it is the only
  rule in this list that reproduces the reference's model rather than a published 68000
  timing.

### 4.6 The reference's slicing is not a source

The reference runs the 68000 a scanline at a time (`m68k_run(line end)`), then the Z80
to the same time; the 68000 overshoots a line end by its last instruction and carries the
remainder.  This does not leak into the 68000's own clock: every instruction is charged
its cost exactly once, interrupts are checked at the top of each line run (the first
boundary at or after the raise, the same boundary our `m68k_sync` uses), and a bus
request runs the Z80 up to the write's own time before stopping it (`gen_zbusreq_w`,
genesis.c 471-509), so the Z80 state the poll sees is the state at the bus-request
time, not at a slice edge.  The measured entries (+42..+105 only) and the 0/+-14 lead
of frames 0..167 (rows 7, 12, 13 only) confirm it.

## 5. The fix (task item 5)

All rules are in `docs/hw/timing_spec_2.md`; a worker who has not read the reference
implements them from there.  They must land together, in the game **and** in the rig
(`check-movies`, `trace-compare`), and with the oracle core's costs for `difftest`
and `check-cycles` (both compare against Musashi), as section 5.3 of that spec says.

| order | rule (docs/hw) | component | change | size |
|---|---|---|---|---|
| 1 | opcode costs, spec 2.8 (rows 2, 4-8) | `tools/m68k/cycles.py` (the table baked into `INSN`), the oracle core's cost table used by rig/difftest/check-cycles (`build/oracle/musashi_cycles.bin` and the core's own counts), `oracle/rig/main.c` | every group of the 2.8 table: `ADD.L Dn/An,Dn`, `SUB.L Dn/An,Dn`, `AND.L Dn,Dn`, `OR.L Dn,Dn` 8; `ADDA.L`/`SUBA.L Dn/An,An` 8; `ADDQ.W #,An` 8; `ADD/SUB/AND/OR.B/.W #imm,Dn` 8; `ADDA.W`/`SUBA.W #imm,An` 12; `ANDI.L #imm,Dn` 16; `TAS` memory 14/16/18/20/22 | 3-4 h with the oracle side |
| 1 | BSET/BCHG/BCLR on Dn, spec 2.9 (row 9) | `tools/m68k/families/` bit emitter (`add_cycles`), oracle core | +2 cycles when (bit number mod 32) >= 16, static and dynamic forms | in the above |
| 1 | MULS spec 2.7, DIVU/DIVS spec 2.1-2.2 (rows 3, 10, 11) | `tools/m68k/families/muldiv.py`, oracle core | MULS `n = popcount(((src<<1) ^ src) & 0xFFFF)`; DIVU/DIVS the step algorithm with the overflow/zero paths | 2-3 h |
| 2 | refresh skip, spec 3.8 (row 12) | `src/platform/sched.c` (one helper on the refresh deadline), the translator (call it from MOVEM.L, register-count shifts/rotates with count != 0, DIVU/DIVS non-overflow), `oracle/rig/main.c` (same helper after the same instructions) | if `start + (14 if a refresh was charged at this start) + the data-dependent part >= deadline`, deadline += 896, no charge | 2-3 h |
| 3 | interrupt entry, spec 1.2-1.3 and 1.5 (row 1) | `src/platform/m68k_rt.c` (`m68k_interrupt`, `m68k_sync`), `oracle/rig/main.c` (`rig_int_ack`) | 350..413 by phase of the acceptance time (the SR-writing instruction's start for an acceptance inside it); accept before a due refresh and charge that refresh at the handler's first instruction | 2 h |
| 4 | status at instruction end, spec 3.6 (only if the check is not yet zero) | `src/platform/vdp_io.c` and the port-call convention (the read needs its instruction's cost) | bits 1, 2, 7, 8, 9 from `S + C` | 2-3 h |

Total about 12-16 hours, about 8 files: `tools/m68k/cycles.py`,
`tools/m68k/families/{muldiv,bit*}.py`, `src/platform/{sched.c,m68k_rt.c,hw.h}`,
`oracle/rig/main.c`, the oracle core cost hooks, plus `docs/DESIGN.md` section 6 (it
states the 308-mclk entry and "the cost depends only on the first opcode word").

Staged verification with `./dev check-timing-lead` (`first_difference` moves at each
stage): after order 1+2 it must move from frame 3 to frame 168 (no difference before the
first level-6 interrupt); after 3 the poll lines must reach `lead=0`; if not, order 4.
Then `./dev check-movies` (game = rig, both configurations), `check-difftest*`,
`check-cycles`, `trace-compare`, `check-ref-pictures`.

Expected effect on the eight movies:
- **sound**: with zero lead at the polls the run should follow the reference past frame
  414, so the sound floors (`floors_sound.txt`) should rise towards the held values
  (level1 2,086 -> about 3,599).  Not proven here: something not exercised before 414
  (section 4.4) could split the runs later.
- **z80-held**: today's strict floors were reached with today's timing; the rules make the
  game's clock follow the reference's, so frames that are equal because both runs are
  timing-insensitive stay equal, and the timing-sensitive exceptions (the 413 lag frame,
  the `idle`/`attract` cutscene lag frames, `frame_differences.md` section 2 class C)
  should move towards the reference.  Risk: a partial set changes lag-frame patterns
  without matching the reference (the interrupt rule alone makes the game late at the
  polls, mean -38); so the floors are checked only after the whole set, and a floor
  that drops is a reason to look at `check-timing-lead`'s first difference, not to
  lower the floor.
- `check-movies` and `trace-compare` break unless the rig gets every rule in the same
  change.

Whether this matches hardware: rows 1-11 make the game more like a real 68000 (published
timings and documented E-clock behaviour).  Row 12 reproduces the reference's refresh
model; it is a model of a real stall, and the platform already uses the reference's
refresh model (3.4), so adopting its skip keeps that model consistent rather than adding
an artefact of the reference's scheduler.

## 6. The test (task item 6)

`./dev check-timing-lead` (`mk/timing_lead.mk`, `oracle/timing_lead.mk`,
`tests/timing_lead/check_timing_lead.py`, expectation
`tests/timing_lead/expected_level1.txt`).  It builds `refemu-time`, runs the reference
and `build/ristar-trace` on `level1` to frame 416, aligns them, and prints the first
instruction-time difference and the lead at the first 710 busy-byte polls (all polls up
to frame 414, the first differing one included), then compares with the expectation.
Today it documents the defect.  Raw output at the base commit:

```
first_difference frame=3 line=161 pc=00028E lead=-14
poll 0 frame=168 line=156 lead=-14
poll 1 frame=168 line=157 lead=-14
poll 2 frame=168 line=173 lead=-14
poll 3 frame=168 line=189 lead=-14
poll 4 frame=171 line=240 lead=112
poll 5 frame=171 line=241 lead=112
poll 6 frame=171 line=257 lead=112
poll 7 frame=171 line=11 lead=434
poll 8 frame=222 line=241 lead=84
poll 9 frame=222 line=241 lead=98
... (700 more poll lines in build/work/timing-lead/check/measured.txt)
polls=710 lead_min=-462 lead_median=49 lead_max=434 lead_mean=45.7 nonzero=688
PASS: check-timing-lead movie=level1 first_difference frame=3 line=161 pc=00028E lead=-14 polls=710 lead_min=-462 lead_median=49 lead_max=434 lead_mean=45.7 nonzero=688
```

The fix worker flips it with `./dev timing-lead-expect` once the leads are zero (expected
file: `first_difference none` and `lead=0` on all 710 lines); `TL_MOVIE`, `TL_FRAMES`,
`TL_POLLS` select another movie or range.  Run time about 25 s, peak memory about 1.5 GB
(the Python alignment).  Integration: `dev`'s `HEAVY_TARGETS` should list
`check-timing-lead timing-lead-expect timing-lead-ref` (it runs both emulators and
builds an oracle binary); until then run it as
`RISTAR_HEAVY_TARGETS="check-timing-lead" ./dev check-timing-lead`.  For `mk/test.mk`
after the fix: add `check-timing-lead` to `TEST_CHECKS`.

## 7. Side question: level1 audio at seconds 4-6

Same cause, acting through the Z80's halt windows instead of the busy byte.  Each poll
and each mailbox write stops the Z80 from the 68000's bus-request write to its release
(1,410 windows in frames 230..414, about 47,000 mclk of halt per frame).  The game's
windows start 0..160 mclk earlier (the lead) and their lengths differ from the
reference's by -28 (159 windows), -14 (182), 0 (1,013), +14, +133 (50), +147 (4) and
+847 (1) mclk; the Z80's accumulated running time drifts by +1,918 mclk over frames
230-300, -875 over 300-360, -735 over 360-414.  The Z80 is therefore paused at other
points of its DAC loop and its DAC writes land at other sample positions, which is what
`check-game-sound` reports (4,936 unmatched DAC bytes, drift up to 34).  Since
`check-sound` reproduces every Z80 write exactly when fed the reference's 68000 access
times, the 68000 access times are the only input that differs before 414.  Not done in
the time box: matching the envelope dip to particular windows.

## 8. Not established

- Whether the four rule groups bring every poll to `lead=0`: the accounting identity is
  exact, but sections 4.4's rules (1.5, 3.6) cannot be separated in these windows and
  could leave a remainder.
- The reference's exact time base for the refresh-skip test of a DIVU/DIVS with a
  memory or immediate source (whether the effective-address time is already counted at
  the test).  Every DIVU in level1 before 414 is `divu.w d6,d7` or `divu.w #$C,d5`; the
  rule in spec 3.8 says what was observed; a probe should confirm the immediate form.
- Which hardware value `ANDI.L #imm,Dn` has (16 reference, 14 User's Manual).
- Frames after 414: the runs diverge; the per-movie sources after 446 were sampled only
  on `options` 447..794.

## 9. A build-graph gap found on the way

In a fresh worktree `./dev build` fails: `src/game/hand/fn_004D10/fn_004D10.c` includes
`names.h`, which only `check-names` writes (`mk/names.mk`).  Workaround used here:
`./dev -- python3 tools/names.py export-header --db db/names --out build/gen/names.h`.
The owner of `mk/game.mk`/`mk/names.mk` should make the hand objects depend on it.

## 10. Oracle side (timing fix, 2026-12-10)

The rig, the instruction difftest and `check-cycles` charge time by `docs/hw/timing_spec_2.md`.
No third-party file was edited.  The rules sit in two project-owned layers.

- `oracle/m68k/timing.{c,h}` is the cost layer over the oracle 68000 core, installed after `m68k_init` by the rig,
  `cycles_dump` and `difftest`.
  - It rewrites the core's per-opcode cost table for the 2.8 forms and the 2.9 static bit-number forms.
  - It wraps the handlers whose time depends on data:
    - DIVU (2.1) and DIVS (2.2): the step algorithm. The overflow path costs 10 for DIVU and base + 4 for DIVS; a zero divide costs 38 + EA.
    - MULS (2.7);
    - BSET/BCHG/BCLR on Dn (+2 when the bit number mod 32 is 16 or more).
  - The handlers report the busy part X of the 3.8 refresh-skip test in `m68k_timing_busy_cycles`. They cover:
    - MOVEM.L: 56 × registers, an empty list included;
    - register-count shifts: 14 × (Dn & 63) when the count is non-zero;
    - DIVU without overflow, and every DIVS with a non-zero divisor.
  - Table convention: DIVU/DIVS entries hold the EA time only, which is what `cycles.py` holds. MULU/MULS stay 38 + EA in the core.
- `oracle/rig/rules.h` holds the scheduling rules, `rig_refresh`, `rig_refresh_skip` and `rig_interrupt_entry_mclk`. `oracle/rig/main.c` uses them as follows:
  - it charges the refresh in the instruction hook, after the interrupt check, and not at a deferred address;
  - it runs the skip test after the body (at deferred addresses too);
  - `rig_int_ack` charges `(50 + (10 - phase) % 10) × 7`, with phase = (t / 7) mod 10.
- `oracle/m68k.mk` adds a rule so that `build/oracle/musashi/m68kops.{c,h}` come from the ops stamp (the gap named in section 9 of the diagnosis brief).

### 10.1 Vectors

`./dev check-timing-vectors` (`oracle/timing.mk`, `tests/timing_lead/check_timing_vectors.py`,
expectation `tests/timing_lead/expected_vectors.txt`) runs 353 single-instruction vectors.

- The vectors are:
  - every 2.8/2.9 form;
  - MULS/DIVU/DIVS operands, including overflow, zero divide, INT_MIN and the EA forms;
  - MOVEM.L and shift skip cases at the boundaries;
  - interrupt acceptance at every phase, at a boundary and inside an SR write, with and without a due refresh.
- The same vectors run on the reference (`vectors_ref`, the reference emulator's objects) and on the rig's core with `rules.h` (`vectors_rig`).
- The check requires that:
  - the reference output is unchanged;
  - the rig equals the reference on elapsed time, refresh deadline and final pc;
  - the reference's per-opcode table equals the rig core's, except the documented convention differences: MULU/MULS +38, CHK +10, TRAP/TRAPV 0 in the reference. Equal totals are shown by vectors.
- Register and flag differences are printed as notes only. On a DIVU/DIVS overflow the reference sets N=1 and C=0, and the core leaves N; 44 vectors show this.

The vectors settled these questions (the spec text is corrected and names its source):

- The skip test does not count EA time. With `divu.w #$1234,d0`, X = 130 cycles:
  - with the deadline at +910 the skip happens;
  - at +911 it does not, and at +938 (X + EA) it does not either.
  - The same holds for `(a0)` and `2(a0,d2.w)`.
- A DIVS overflow does run the test, with X = 16 or 18 cycles. A DIVU overflow and a zero divide do not.
- Acceptance inside an SR write takes the phase from S + R (vectors 700 -> 560, 707 -> 553).
- Rule 1.5 is confirmed: accept before a due refresh and charge that refresh at the handler's first instruction (392, deadline +1246).
- A zero divide costs 38 + EA.
- DIVS needs no special case for an INT_MIN dividend. Time and result are decided separately (0xFFFF/1 costs 120 and overflows).
- The 2.9 dynamic forms are confirmed (mod 32).
- MOVEM.W and immediate or memory shifts run no test.
- `ANDI.L #,Dn` takes 16 cycles on the reference and the rig follows that. A measurement cannot settle the hardware value (14 in the User's Manual, 16 in Yacht.txt).
- Rule 3.6 is not needed; see 10.2.

### 10.2 Rig against the reference on level1

The method of section 1 was run with the rig in place of the game (`tests/timing_lead/rig_as_game.sh`, 416 frames, empty deferral set).

- All 710 polls show `lead=0`.
- Every aligned instruction shows lead 0, except 33 records at frame 159, pc 004E50/004E52. These are control-port writes in a FIFO wait loop: the reference holds 154 mclk at another iteration than the shared `vdp_io` model, and the two re-converge at the `rts`. This existed before the fix and comes from the platform model, not from a 68000 rule.

`./dev check-timing-lead-rig` keeps this as a check (`oracle/timing_lead.mk`; expectation in
`tests/timing_lead/expected_rig_level1.txt`; about 30 s, 1.5 GB).  Its last line:

```
PASS: check-timing-lead-rig movie=level1 first_difference frame=159 line=22 pc=004E52 lead=154 polls=710 lead_min=0 lead_median=0 lead_max=0 lead_mean=0.0 nonzero=0
```

`tests/timing_lead/tl_collect.py` was corrected. It used to infer the reference's refresh and skip flags from the relative deadline, which misread two cases:

- a refresh at the last instruction of a frame;
- a skip that leaves the deadline at the next start + 896, which was read as a refresh.

It now uses the absolute deadline and requires that the deadline moved.

It also used to detect a new game frame only when the dumped counter dropped by more than half a frame.
- The counter only rises inside a frame.
- At frame 790, pc 062076, a VDP write stalled across the frame end. The drop was then only 269,869 mclk, so every later game time was one frame low.
- Any drop of the counter now starts a new frame.

Run over 1000 frames, the rig and the reference align 1:1: 11,937,002 matched records.
- Every lead is 0, frames 790-999 included.
- The only exception is the 33 frame-159 records above (leads 154 and 168).

## 11. The fix (game side, 2026-12-10)

The game charges time by `docs/hw/timing_spec_2.md`, with the same numbers as the rig (section 10). Where the rules live:

- **Instruction costs (2.8)**: `tools/m68k/cycles.py`, the table that `INSN` bakes in. The changed groups are:
  - `ADD/SUB/AND/OR .B/.W #imm,Dn`: 10 -> 8;
  - `ADD.L/SUB.L Dn,Dn` and `An,Dn`, `AND.L/OR.L Dn,Dn`: 6 -> 8;
  - `ADDA.W/SUBA.W #imm,An`: 14 -> 12;
  - `ADDA.L/SUBA.L Dn,An` and `An,An`: 6 -> 8;
  - `ADDQ.W #n,An`: 4 -> 8 (`SUBQ.W #n,An` was already 8);
  - `ANDI.L #imm,Dn`: 14 -> 16, which follows the reference (the User's Manual lists 14);
  - `BCHG/BSET #n,Dn`: 12 -> 10, `BCLR #n,Dn`: 14 -> 12; the translator adds 2 when bit 4 of `n` is set (2.9);
  - `BCHG/BSET Dm,Dn`: 8 -> 6, `BCLR Dm,Dn`: 10 -> 8; 2 more at run time for a bit number of 16-31 (2.9);
  - `BTST Dn,#imm`, an invalid immediate destination: 8 -> 10. `BTST` with a Dn destination did not change;
  - `TAS` memory, every mode: 4 less (`(An)` 18 -> 14 ... `abs.L` 26 -> 22);
  - `DIVU` (140 + EA) and `DIVS` (158 + EA), every source mode: EA only; the divide time is added at run time.

  That is 1906 opcodes in 58 groups (review 0011, `build/work/review-0011/diff_table.txt`). No memory-source
  form and no `.L #imm,Dn` form changed. `check-cycles` compares the whole table with the oracle core's.
- **Data-dependent costs (2.1, 2.2, 2.7, 2.9)** are computed at run time by the helpers in `src/platform/m68k.h`. The translator emits the calls:
  - `m68k_muls_extra_cycles(src)` for MULS;
  - `m68k_divu_cycles(dividend, divisor)` and `m68k_divs_cycles(...)`: the step algorithm, including the overflow paths;
  - for BSET/BCHG/BCLR on Dn, +2 when the bit number mod 32 is 16 or more (`tools/m68k/families/bit.py`, `muldiv.py`).

  `tools/m68k/program.py` `extra_max_cycles` bounds these extras for the sync-point contract: MULU/MULS 32, DIVU 136, DIVS 156, bit 2.
- **Refresh (3.4, 3.8)**: the refresh deadline is now the CPU's own state, `struct cpu.refresh_deadline`, not a scheduler event.
  - `m68k_refresh(c)` charges 14 at an instruction start that is at or after the deadline, and moves the deadline to that start + 896.
  - `m68k_refresh_skip(c, X)` implements 3.8: if `c->cycles + X >= deadline`, the deadline moves by 896 and nothing is charged. `c->cycles` is the start plus the refresh charged at that start.

  The translator emits the skip after the body of three kinds of instruction:
  - MOVEM.L: X = 56 × registers, an empty list included;
  - register-count shifts: X = 14 × count, when count != 0;
  - DIVU (non-overflow path only) and DIVS (every non-zero divisor).

  `sched.c` keeps the deadline in `cycle_end`, so that `INSN` stops there. `hw_sync` does not process the deadline; `m68k_sync` charges it after the interrupt test (1.5). `frame_end` re-bases the deadline with the frame.
  This is **the reference's refresh model**, not a published 68000 timing. The platform already used that model (3.4), and the skip keeps it consistent.
- **Interrupt entry (1.2-1.5)**: `m68k_interrupt` in `src/platform/m68k_rt.c` charges `m68k_interrupt_entry_mclk(t)` = `(50 + (10 - phase) % 10) × 7`, with phase = (t / 7) mod 10 and t the acceptance time.
  - For an acceptance inside an SR-writing instruction, t is that instruction's S + R.
  - For a boundary acceptance, the refresh due at that boundary is charged at the handler's first instruction (`m68k_refresh` after the entry).
- **Hand-written functions**: `src/game/hand/fn_004D10/fn_004D10.c` (and its candidate copy) changed `CHARGE(448)` to `CHARGE(462)`. The function contains `andi.l #$FFFF,d0`, whose cost went from 14 to 16 cycles; verify-leaf demanded this one change.
  - The other 14 shipped functions pass verify-leaf unchanged. None of them contains MOVEM.L, a register-count shift, DIVU or DIVS.
  - A hand function that replaces a MOVEM.L, register-count shift, DIVU or DIVS must call `m68k_refresh_skip(c, offset + X)`. Here offset is the original time from the last sync point to that instruction's start, and X is the busy part.

    Example: the verifier's accepted case `tests/verify_leaf/accepted/status_register` (004C24, `movem.l a0-a2`) calls `m68k_refresh_skip(c, 112 + 168 + 168)`.

    For that, `tools/verify_leaf.py` admits `m68k_refresh_skip` in its call allow-list. `tests/verify_leaf/harness.c` also puts the generated refresh deadline within 4096 mclk of the start (derived from bits of `cycles`, so the random stream of every other field is unchanged); before, the deadline was 64 random bits, so the skip test always went one way and a wrong X passed.

    Measured on that case at 2000 states:
    - no call, X too small by 168, and X too large by 1 are all rejected (`cpu_refresh_deadline`);
    - X too small by 1 passes, because it needs the deadline at one exact value (1 in 4096 per state).

    The candidate `candidates/fn_004C24` (not shipped) still lacks the call and fails on `cpu_refresh_deadline` until it is added.
- Rule 3.6 (status at instruction end) is not needed; see 11.2.

Tests: `tests/platform/test_core.c` has interrupt entry by phase, acceptance inside an SR write, accept-before-refresh, refresh charge, refresh skip, and all divide and MULS vectors of the spec. `tests/platform/test_sched.c` covers the refresh charged by the CPU after `hw_sync`. `tests/platform/test_cycle_rules.py` covers the table rows and the emitted helper and skip calls.

`tests/translate/run_tests.py` changed in two places:
- `irq-inside-move-to-sr` now expects 462 = 112 (`move #$2300,sr`) + 350 (entry, phase 0). Before, it expected 112 + 308.
- The harness's `cpu_start` sets `refresh_deadline = 1 << 60` next to `cycle_end = 1 << 60`, because the refresh is now CPU state rather than a scheduler event.

### 11.1 Measured with the shipped deferral set

`./dev check-timing-lead` (the expectation was rewritten with `./dev timing-lead-expect`):

```
PASS: check-timing-lead movie=level1 first_difference frame=159 line=22 pc=004E52 lead=154 polls=710 lead_min=-56 lead_median=0 lead_max=147 lead_mean=1.0 nonzero=35
```

- Before the fix, at the base: `first_difference frame=3 ... polls=710 lead_min=-462 lead_median=49 lead_max=434 lead_mean=45.7 nonzero=688`.
- Now polls 0-153 (frames 168-279) are 0. The first non-zero poll is number 154, at frame 280.
- The first difference reported, at frame 159, is the FIFO wait loop at 004E50/004E52 described in 10.2 (platform model, existed before the fix).

The 35 non-zero polls all come from deferral (DESIGN.md section 4). At a deferred address (the internal addresses of the 15 shipped hand functions), the game, the verifier's reference run and the rig do not sync, and so do not charge the refresh. They charge it at the next sync point, and the deadline is re-based from there.

Measured on level1 to frame 416: 30 of the reference's refreshes fall on deferred addresses.

| Hand function | Refreshes on deferred addresses |
|---|---|
| fn_0C8A98 | 12 |
| fn_004E5E | 7, the first at 004E6A in frame 159 |
| fn_01045A | 6 |
| fn_00661E | 4 |
| fn_004D10 | 1 |

Each one moves the game's refresh pattern by up to one period. The lead shows at the next poll window.

So game == rig there, which is the deferral contract, but game != reference.

Making them equal needs one of two changes, and both are outside this fix:
- a refresh check at every original instruction boundary inside a hand function (per-instruction charges instead of `CHARGE(sum)`), together with a contract change so the verifier's reference run and the rig charge the refresh at deferred addresses;
- or not shipping those five functions.

### 11.2 Measured without deferral

`./dev nohand NOHAND_DEFER=<empty file>` (the no-hand build, since retired) translated every function, so there were no deferred addresses. Results:

- **level1, 416 frames**: all 710 polls lead 0.
- **level1, 1000 frames** (`check_timing_lead.py --frames 1000`): 11,937,002 aligned instructions, 1:1 except the frame-159 FIFO loop. Every lead is 0 or exactly one frame (see the artefact below), so lead is zero through frame 999.
- **random, 1000 frames**: same result. Its input equals level1's in effect up to frame 1000.
- **options, 1500 frames** (`tl_collect.py` plus a streaming 1:1 comparison; its input first differs from the others at frame 1100): the same instruction stream and lead 0 through frame 1499.

The polls themselves end at frame 414 (712 polls in 700 frames), so past 414 the measure is every aligned instruction, not the polls.

Measurement artefact in `tests/timing_lead/tl_collect.py`, since fixed on the oracle side (any drop of the dump counter now advances the frame): `collect_game` infers a new game frame when the frame-relative time drops by more than half a frame. At frame 790, pc 062076 `move.w (a7)+,(a6)` (a VDP write that stalls about 626k mclk) crosses the frame end. The drop is only 269,869 mclk, so the frame is missed, and every later game time reads exactly 896,040 low.

### 11.3 Build-graph gap: stale translated objects

`struct cpu` gained `refresh_deadline` between `pending` and `insn_pc`. The pattern rules in `mk/game.mk` make a translated object depend only on its `build/gen/gen_NNN.c` and `gen.h`. The `-MMD` `.d` files are written but never included.

When the translator rewrote a `gen_NNN.c` byte for byte the same (here gen_011, gen_012, gen_017 and gen_functab, in `build/game-obj/` and `build/game-obj-trace/`, plus `build/defer/trace/defer_set.o` and `build/nohand/hand_shim.o`), the object kept the old layout. Its `INSN` then wrote `insn_pc` into `refresh_deadline`.

The first effect is at level1 frame 1747 (0203D8 onwards). The game charges a refresh on almost every instruction, and `check-hand`'s 3600-frame `trace-compare` finds the game 14 mclk late at instruction 20,635,049. A debug print showed `refresh_deadline` equal to the pc (0x0203D8 = 132056).

The measurements in 11.1 and 11.2 were taken before the stale objects were found. After the rebuild, `check-timing-lead` gives the same 35. The no-deferral runs in 11.2 showed lead 0 on every instruction to frames 999 and 1499, which a corrupted deadline would have broken, so the stale code did not run there.

Fix for an existing tree: delete the objects older than `src/platform/m68k.h` and rebuild. The graph is now fixed: `mk/game.mk` includes the `.d` files (11.5).

### 11.4 Effect on the movies, fifteen hand functions shipped (base e21f369; superseded by 11.5)

`check-ref-pictures`: frames equal to the reference / within 64 pixels. "Before" is the stored floor.

| movie | held before | held after | sound before | sound after |
|---|---|---|---|---|
| attract (9000) | 3515 / 3591 | 3766 / 3875 | 5282 / 5620 | 8712 / 8799 |
| idle (3000) | 2624 / 2694 | **2597 / 2692** | 2683 / 2792 | 3000 / 3000 |
| level1 (3600) | 3599 / 3600 | 3600 / 3600 | 2086 / 2313 | 3600 / 3600 |
| options (3400) | 3399 / 3400 | 3399 / 3400 | 3399 / 3400 | 3400 / 3400 |
| pause (3200) | 3199 / 3200 | 3200 / 3200 | 1757 / 1854 | 3200 / 3200 |
| random (6000) | 5999 / 6000 | 6000 / 6000 | 2115 / 2669 | 6000 / 6000 |
| round1_long (14000) | 13995 / 14000 | 13998 / 14000 | 1812 / 1987 | 14000 / 14000 |
| sound_test (1740) | 1739 / 1740 | 1740 / 1740 | 1739 / 1740 | 1740 / 1740 |

**idle held drops.** In the held configuration (`--z80-held`; the reference has no such mode) both the base and the fixed game leave the reference at frame 2576 with a lag shift.

| | frames 2576-2924 equal to the reference at offset 0 | best offset |
|---|---|---|
| base | 30 (alternate frames of a 2-frame animation) | 2 frames, 98 equal |
| fix | 0 | -1 frame, 86 equal |
| fix, sound configuration | 349 of 349 | 0 |

The lag frame 413 is fixed in both configurations. The drop is lost coincidences inside a range that already differed, not a new split.

`movies/user_round1_clear` (from main eb8e684, 20,520 frames, sound configuration):
- base: 1,502 equal. It first differs at frame 413 and traps `UNKNOWN TARGET 0049B2 from 004982` at frame 10,273.
- fix: 19,784 equal. It first differs at frame 5,638 and runs to the end without the trap.

Speed: level1, 3600 frames, `ristar-headless`, alternating runs at load average 5.6. Base 10.12 / 10.29 / 10.57 s, fix 9.92 / 9.83 / 10.15 s. No slowdown.

### 11.5 Five functions un-shipped (coordinator's decision, 2026-12-10)

`fn_0C8A98`, `fn_004E5E`, `fn_01045A`, `fn_00661E` and `fn_004D10` are no longer shipped; section 12 explains why. Their sources stay in `candidates/fn_*/`; the five candidate sources are byte-identical to the shipped ones. `tools/hand_accept.py` has no un-ship operation, so the manual equivalent is:

1. delete their five lines from `src/game/replacements.txt`;
2. delete `004E5E R3,R5` from `src/game/hand/readability_debt.txt`, because `check-shipped` refuses debt for a function that is not shipped;
3. delete `src/game/hand/fn_{0C8A98,004E5E,01045A,00661E,004D10}/`;
4. build from clean. The deferral set `build/gen/deferred.txt` (70 -> 39 addresses), the no-hand shim (since retired) and the shipped stamp were generated from `replacements.txt`.

`PASS: hand-shipped functions=10`.

With ten shipped (clean build):

```
PASS: check-timing-lead movie=level1 first_difference frame=159 line=22 pc=004E52 lead=154 polls=710 lead_min=0 lead_median=0 lead_max=0 lead_mean=0.0 nonzero=0
PASS: check-hand functions=10 executed=8 never_executed=2 readability_debt=3
PASS: check-verify-leaf accepted=14 mutants_rejected=74/74 open_attacks=1
```

`first_difference` is the frame-159 FIFO wait loop (10.2), not a poll. The expectation now holds lead 0 on all 710 polls.

Build graph (11.3): `mk/game.mk` then ended with `-include` of the `.d` files of every game, trace, defer and no-hand object.

The proof:
- `make -n` after touching `m68k.h` lists 90 translated objects to recompile; with the old file it lists 0.
- A probe field added to `struct cpu`, then `./dev build`, left no object in `build/game-obj*`, `build/defer` or `build/nohand` older than the header, and recompiled gen_011/012/017/functab, which were stale before. The header was then restored.

The rig has the same gap in `oracle/rig.mk` (reported to its owner).

Frames equal to the reference (equal / within 64 px). Old is the stored floor; new is measured with ten shipped.

| movie | held old -> new | sound old -> new |
|---|---|---|
| attract (9000) | 3515/3591 -> 3766/3875 | 5282/5620 -> 9000/9000 |
| idle (3000) | 2624/2694 -> 2597/2692 | 2683/2792 -> 3000/3000 |
| level1 (3600) | 3599/3600 -> 3600/3600 | 2086/2313 -> 3600/3600 |
| options (3400) | 3399/3400 -> 3399/3400 | 3399/3400 -> 3400/3400 |
| pause (3200) | 3199/3200 -> 3200/3200 | 1757/1854 -> 3200/3200 |
| random (6000) | 5999/6000 -> 6000/6000 | 2115/2669 -> 6000/6000 |
| round1_long (14000) | 13995/14000 -> 13998/14000 | 1812/1987 -> 14000/14000 |
| sound_test (1740) | 1739/1740 -> 1740/1740 | 1739/1740 -> 1740/1740 |
| sound_theater (4400, main) | 4399/4400 -> 4400/4400 | 4399/4400 -> 4400/4400 |
| grab_b (7000, main) | 6999/7000 -> 7000/7000 | 2128/2647 -> 7000/7000 |
| user_round1_clear (20520, main) | 1502/1963 -> 19357/19540 | 1502/1963 -> 20520/20520 |
| boss_rush, round_select, time_attack (main) | cannot run on this base | cannot run on this base |

The main movies' old floors are main eb8e684's. boss_rush, round_select and time_attack stop on `UNKNOWN TARGET 060E70` / `05BAAA from 0559DC kind c`: those indirect targets are in main's database and not in this base. With fifteen shipped, attract sound was 8712 and user_round1_clear sound 19,784; the five un-shipped functions account for the rest.

### 11.6 Every function with deferred addresses un-shipped (review 0011 MF1, 2026-12-10)

Zero lead on level1's 710 polls says nothing about a hand function that does not run before frame 416. Of the ten in 11.5 only `fn_0044AE` and `fn_0C8DC0` run there. Later in level1 the reference already charges refreshes on deferred addresses of `fn_0C9D78` (from frame 1198, also in options), `fn_008F32` (1746) and `fn_041F34` (1749) (section 12). Neutrality cannot be shown movie by movie, so the rule is structural: no shipped function may have a deferred address.

Deferred addresses per shipped function, from `build/gen/functions.json` and `build/gen/deferred.txt` before this step: 02B758 4, 015FC8 9, 0C9D78 4, 0C9D4E 2, 05844A 2, 006A7E 3, 041F34 8, 008F32 7 (39 in all), 0044AE 0, 0C8DC0 0. Those eight are un-shipped the same way as in 11.5:
1. delete their lines from `src/game/replacements.txt`;
2. delete `05844A R4,R5`, `0C9D4E R5` and `0C9D78 R5` from `src/game/hand/readability_debt.txt` (the list keeps its header only);
3. delete `src/game/hand/fn_{02B758,015FC8,0C9D78,0C9D4E,05844A,006A7E,041F34,008F32}/` (each `.c` is byte-identical to `candidates/fn_*/`);
4. build from clean.

Shipped in the decompiled build only (side-build T2): `fn_0044AE` and `fn_0C8DC0`, one instruction each. `build/gen-decomp/deferred.txt` is empty, so the decompiled build is the pure translation plus two exact one-instruction replacements; the exact build is the pure translation and links no hand-written function. `./dev check-deferral-empty` (`mk/timing_lead.mk`) reads `build/gen-decomp/deferred.txt` and fails when it has a line.
- On the decompiled tree it prints `PASS: check-deferral-empty deferred=0 file=build/gen-decomp/deferred.txt`.
- With `DEFERRED_SET=` set to a two-line file it prints `FAIL: check-deferral-empty deferred=2 ...: hand-written functions with deferred addresses cannot ship until the new timing contract exists`.

Results (clean build):

```
PASS: check-timing-lead movie=level1 first_difference frame=159 line=22 pc=004E52 lead=154 polls=710 lead_min=0 lead_median=0 lead_max=0 lead_mean=0.0 nonzero=0
PASS: check-hand functions=2 executed=2 never_executed=0 readability_debt=0
FAIL: check-verify-leaf accepted=14/14 mutants_rejected=74/74 open_attacks=1 failing=names-identity,readability-debt
```

`check-verify-leaf`'s two failing self-tests need shipped material:
- `names-identity`: "no shipped function records a used names.h value";
- `readability-debt`: "the debt list is empty or missing".

Neither shipped function records names, and the debt list is now empty. Every accepted fixture and every mutant still behaves as before. The self-tests are reported to their owner, not changed.

Floors: every number in the 11.5 table is unchanged, both configurations: the 8 base movies, sound_theater, grab_b and user_round1_clear. The idle held run is still 2597/2692 (section A of review 0011). level1 already reached 3600/3600 in both configurations, so the frames after 1198 that the review asked about give the same pictures with the three functions translated. boss_rush, round_select and time_attack still cannot run on this base.

Build graph, web: `mk/web.mk` now ends with the same `-include` of its objects' `.d` files.
- After a translated web object was built, and `m68k.h` was touched, `make -n` recompiles it with the new `web.mk` and does not with the old one.
- The header's time stamp was restored afterwards.

## 12. Dead end: the lump-charged deferred hand function (2026-12-10)

Note of 2026-12-18: this section stands for exact timing. The decompiled build does not aim at it (docs/DESIGN.md, "Two builds"): hand-written functions with deferred addresses ship there, `check-deferral-empty` is retired, and `check-hand` gates the decompiled build against the rig under its own deferral set.

The current hand-function contract (DESIGN.md section 4) has three parts:
- A replacement syncs only at its entry and its `sync=` points.
- It adds the original cost as `CHARGE(sum)`, often at the end.
- Every other instruction address of the replaced function is deferred: the game, the verifier's reference run and the rig do not sync there.

That contract **cannot be exact in time** against the reference. The project now treats it as a dead end for exact timing. Every hand-written function with a deferred address is un-shipped and stays a candidate: the five measured below first (11.5), then the eight others (11.6). `check-deferral-empty` keeps the deferral set empty until a replacement contract exists.

### What the reference does inside such a function

The reference charges the DRAM refresh (spec 3.4) at whichever instruction start first reaches the refresh deadline. It then moves the deadline to that start + 896. That instruction can be any instruction of the function.

A deferred replacement has no instruction boundaries, so the refresh is charged at the next sync point instead, and the deadline is re-based from there. Every later refresh, and so the time of every later bus access, moves by up to one 14-mclk step. In check-timing-lead this shows as leads of ±14, accumulating to -56 and +147 by frame 414.

Reference refreshes charged on a deferred instruction, level1. Columns: frames 0-415 (from `check-timing-lead`'s `ref.npz`) and frames 0-1749 (a `tl_collect.py` run).

| function | 0-415 | 0-1749 | first frame | instructions where the reference charged it |
|---|---|---|---|---|
| fn_0C8A98 | 12 | 205 | 227 | 0C8A9A `move.b ($2,a5),d1`, 0C8A9E `subq.b #1,d1`, 0C8AA6 / 0C8AAA `move.b d0,($F/$E,a5)`, 0C8AAE `rts` |
| fn_004E5E | 7 | 11 | 159 | 004E66 `moveq #$12,d7`, 004E6A `dbf d7` (the loop) |
| fn_01045A | 6 | 313 | 394 | 01045E `move.w ($EA0C).w,d1`, 010462 `and.w d0,d1`, 01046E `bclr #1,($2,a0)`, 010474 `rts` |
| fn_00661E | 4 | 74 | 348 | 006628 `addi.w #$80,d0` |
| fn_004D10 | 1 | 7 | 215 | 004D16 `lsl.l`, 004D18 `lsr.w`, 004D1E `swap`, 004D20 `rts` |
| fn_0C9D78 (un-shipped in 11.6) | 0 | 2 | 1198 | 0CA2A4 / 0CA2AA `move.b #0,($12/$13,a5)` |
| fn_008F32 (un-shipped in 11.6) | 0 | 1 | 1746 | 008F3C `lsl.l #3,d0` |
| fn_041F34 (un-shipped in 11.6) | 0 | 1 | 1749 | 041F3E `bhi.s` |

With those five shipped, 35 of 710 polls were non-zero. The first non-zero poll was #154 at frame 280, behind refreshes in fn_004E5E (frame 159) and fn_0C8A98 (frame 227). Un-shipping the five gives 710/710 at lead 0 (11.5).

The other three show that the same thing happens to any deferred function once a run is long enough. They do not reach a poll in level1, which ends its polls at frame 414.

Other effects inside deferred code, measured on the same runs:
- **Interrupt acceptance**: none. Of 3,221 interrupt entries in 1,750 level1 frames, none returns to a deferred address. The functions are short and run with interrupts enabled, so a level-4/6 interrupt could arrive there; it did not in these runs. If one did, the game would accept it at the next sync point, up to the 1120-mclk lump limit late. That is the same class of error with a larger step.
- **Refresh skip (3.8)**: none of the 15 functions contains MOVEM.L, a register-count shift, DIVU or DIVS. They need no skip; if they did, `m68k_refresh_skip` would have to be called with the original offset from the last sync point (11, verifier).
- **Bus access times**: the replacements read and write RAM only. No VDP, Z80 or I/O access sits inside a lump in these functions, so no hardware saw a wrong access time. A lump that contains such an access would add that error.

### What a replacement contract needs for exact timing

- The refresh test at each original instruction start. That means the original per-instruction costs inside the replacement (or a generated table of them), not one `CHARGE(sum)`.
- Interrupt acceptance at each original boundary, or a proof that the function always runs with the mask raised.
- The verifier's reference run and the rig must do the same at those boundaries.

The comparison already sees the refresh deadline: `struct cpu.refresh_deadline` is a compared field. So the verifier would reject a replacement that gets these wrong, provided the generated deadline lands near the start (the harness change in 11).
