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
