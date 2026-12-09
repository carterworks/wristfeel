# Platform fixes from the rig comparison

Work on the GAME world (`src/platform/`). The rig runs the ROM on the Musashi oracle
through our platform layer; `refemu` (Genesis Plus GX) is the reference. Movies
`level1` (3600 frames) and `idle` (3000 frames), compared column by column per frame.

Every item below was found by taking the earliest `first_diff`, proving the cause with
the reference's documented behaviour, then fixing it in the platform.

## Before

```
level1: fb equal=1517 first_diff=413  ram equal=197 first_diff=152
        vram equal=1025 first_diff=167 cram equal=3502 first_diff=623
        vsram equal=3560 first_diff=621 regs equal=3152 first_diff=0
idle:   fb equal=948  first_diff=413  ram equal=195 first_diff=152
        vram equal=710  first_diff=167 cram equal=2242 first_diff=623
        vsram equal=2412 first_diff=621 regs equal=2983 first_diff=0
```

## After

```
level1: fb equal=2085 first_diff=413  ram equal=209  first_diff=168
        vram equal=1580 first_diff=181 cram equal=3600 first_diff=-
        vsram equal=3599 first_diff=796 regs equal=3597 first_diff=168
idle:   fb equal=2593 first_diff=413  ram equal=488  first_diff=168
        vram equal=2496 first_diff=181 cram equal=2958 first_diff=2578
        vsram equal=2585 first_diff=2577 regs equal=2999 first_diff=168
```

Frames 0..167 now match in every comparison column (`fb`, `ram`, `vram`, `cram`,
`vsram` and the VDP register file), and their full state dumps (RAM, VRAM, CRAM, VSRAM,
VDP registers) are byte identical. From frame 14 the CPU register dump at a frame
boundary can still differ by one instruction's position inside the boot's ROM checksum
loop, i.e. by less than one loop iteration (126 mclk); that is the Musashi/GPGX
per-instruction cycle-count difference, not a state difference.

## 1. Start-up phase: the 68000 resumes 229 lines plus 1004 mclk into the first frame

Symptom: `regs` frame 0 (`d6`, `a6`), i.e. the whole boot was one shifted position.

Cause: `hw_reset()` started the CPU at master clock 0, so the rig gave the game a full
frame of CPU time in frame 0; the reference starts the 68000 part-way into the frame.

Evidence: with `d6` as the RAM-clear counter (`$262 dbra`), the reference had done 629
iterations of the clear loop by the end of frame 0 and the rig 5647: a difference of
5018 iterations. The loop is 22 cycles per iteration plus the clear's remaining budget,
so the rig had ~110 900 extra CPU cycles, and `docs/hw/gpgx_behaviour.md` 8 gives
`genesis.c:gen_reset` as `(262 - 192 + 159) * 3420 + 1004 = 784184` mclk, rounded down to
a multiple of 7 and followed by the 40-cycle reset exception: the first instruction is at
784462. Dumping our first 12 frames after starting there reproduced the reference's
`d6`/`a6`/`pc` exactly.

Fix: `hw_reset()` starts `g_cpu.cycles` at `RESET_START_MCLK` (784462 mclk) and primes the
bus-refresh deadline the way `m68kcpu.c:396` does (`floor(cycles/896)*896 + 896`). The
scheduler then replays the line events that already happened in that first frame
(nothing is rendered while the display is off).

## 2. DMA transfers are spread over the frame, registers change at the end

Symptom: `regs` 19-22 at frames 0 and 1: reference `FF FF 00 00` (an armed fill DMA,
length/source registers untouched), rig `00 00 FF FF` (transfer already finished).

Cause: `dma_fill_run`, `dma_68k_bus` and `dma_copy_run` ran the whole transfer inside the
VDP access that armed it and called `dma_finish()` immediately.

Evidence: the reference's documented `vdp_dma_update` (`docs/hw/gpgx_behaviour.md` 5.5)
grants a budget per VDP update point (the whole blanking period at the frame start, one
line otherwise) at 204/166 bytes per blank line and 18/16 per active line, and only
updates `reg[19..22]` when the length reaches 0. A diagnostic build of the reference with
`LOGVDP` printed the fill of 0xFFFF bytes progressing 137 bytes at the arming write, 204
per active line and 7548 at the next frame start, finishing at the start of frame 2 - which
is exactly where the reference's register dump changes.

Fix: `vdp_dma_update(cycles, line_start, frame_h)` mirrors the documented budget and rate
arithmetic, transfers only that many units, and calls `dma_finish()` when the length
reaches 0. The source pointer is kept in a `dma_src` register like the hardware does.
`sched.c` calls it at the frame start (0,0), at line 261 and on every active line, which
are the reference's update points; a 68k-bus transfer keeps the CPU frozen to the budget
end exactly like the reference (the CPU counter is set to the end).

## 3. The FIFO uses the measured access slots, not an even spread

Symptom: CPU position inside the decompressor and VRAM-fill loops drifted by up to ~8 000
mclk per frame (frames 159..164 differed in `cpu` while RAM/VRAM still matched).

Cause: `fifo_slot_mclk()` spread the 16/18 FIFO slots evenly over the line (190 mclk
each). The hardware's slots are bursty: 2 slots 128 mclk apart, then a 256 gap, etc.

Evidence: comparing the reference's `LOGVDP` data-port writes with ours (matched by
address and data: all 24 572 writes of the first 170 frames are identical) showed our
stall exit times restarting the loop at a different phase after each line boundary,
e.g. at frame 163: `ref cycles 121641 vs rig 120612` (delta 1029) then `ref 142324 vs rig
134533` (delta 7791) inside the same `move.l Dn,(An)` loop, while our slot spacing was a
constant 380 mclk per VRAM word and the reference's alternated 256/385/259/252.

Fix: `fifo_timing_h32`/`fifo_timing_h40` hold the measured slot offsets and
`fifo_completion()` reproduces the reference's snap-to-next-slot plus `fifo_byte_access`
(one slot for CRAM/VSRAM, two for VRAM). After this, frames 159..167 match exactly.

## 4. The H40 H counter in the HSYNC-low region was off by one

Symptom: none in `level1`/`idle` (the boot code never reads the HV counter), but an
HV-counter read between mclk 288 and 651 of a line returned one count too high.

Cause: `hcounter_h40()` approximated the irregular 16..20 mclk run lengths of that region
with a single 19 mclk spacing.

Evidence: dumping the reference's measured counter table and comparing it with our
function over all 3420 line offsets: 46 mismatches, all in 288..651; the H32 formula
matches all 3420.

Fix: encode the measured run lengths of that region; the function now reproduces all 3420
offsets. `tests/platform/test_vdp_io.c` checks 0xB6/0xE4/0xE5..0xF8/0xA4 boundaries.

## Remaining first divergence

`ram`/`regs` frame 168 (`idle`) and 168 (`level1`); the earliest *visible* column change.
`regs` differ in reg 1 (`64` vs `74`) and reg 20-22 (reference `00 FF FF`, rig `02 00 FB`;
reg 19 is `00` in both) - i.e. the snapshot catches the two runs on either side of the
DMA-block setup at `$43EA..$4430`: the reference has not written that block's register 1
and length/source values yet, the rig has. `ram` differs in 3 bytes of the stack at
`$FFFDB7..$FFFDB9` (the SR and the `move.w #$82,-(A7)` word of that block); `cpu` differs
in `a7` by 2, `sr` (`$271C` against `$2710`) and `pc` (`$43F2` against `$4430`).

What the two runs share: every RAM/VRAM/CRAM/VSRAM/register byte through frame 167, the
whole list of VDP data-port writes (all 24 572 of the first 170 frames identical in
address and data, and the same total - 1 035 558 - over 1200 frames), and the frame-end
CPU overrun to within 30 mclk (`m68k.cycles` 896 054 against 896 084 at the end of frame
168).

What is left is a sub-frame phase difference of a few hundred mclk that decides which
instruction of a subroutine the frame snapshot lands on; it becomes visible in the
interrupt-driven section that runs the `$43EA` VDP DMA block, where ours is two
instructions past the reference's position. It then shows up as small periodic
`vram`/`fb` differences (a tile decompression caught at a different byte) and in the
3-byte stack difference above.

Two conventions outside this task's files account for that phase; both are worth fixing
elsewhere:

1. **Interrupt entry cost.** `oracle/rig/main.c:rig_int_ack` and `src/platform/m68k_rt.c`
   charge a fixed 44 CPU cycles (308 mclk). The reference charges
   `m68ki_cycle_interrupts[(cycles/7) % 10]` = 50..59 cycles (350..413 mclk), depending on
   the 68000's phase (`docs/hw/gpgx_behaviour.md` 9). That is a 42..105 mclk difference per
   interrupt, i.e. per frame once the game enables VINT.
2. **FIFO stall exit time.** The reference sets `m68k.cycles` to the slot completion time
   *inside* the data-port handler and adds the instruction's own cost afterwards, so a
   stalled write ends `cost` mclk later than the slot. Our `INSN` charges the cost before
   the handler runs, so `vdp_io.c` can only end the instruction at the slot time. Making
   this exact needs the instruction start (or cost) visible to VDP accesses, e.g. a new
   `insn_start` field in `struct cpu` written by `INSN`; that is an `m68k.h` change, so it
   was not made here.

## Not a platform issue

- The reference's own `vdp_dma_update` computes the first blanking budget as an unsigned
  difference and wraps when `m68k.cycles` is already past the frame position (the reset
  frame). We clamp a negative budget to zero instead; no such call occurs in these movies.
- `./dev build` currently fails on a missing `build/gen/gen_031.c` (translation output
  mid-regeneration), not on anything in `src/platform/`.

## 2026-12-09 - YM2612 busy bit kept, interrupt entry cost discarded, sprite dot limit

A task ("platform timing 2") implemented two rules of `docs/hw/timing_spec_2.md` and died
before finishing.  This section replaces its notes.  Every count below is game frames whose
framebuffer hash equals the reference emulator's (`build/ref/<movie>/hashes.txt`), measured
with a private rig built from exactly the listed platform sources (the rig equals the game on
every column of every movie, re-checked at the end).

| platform sources | idle /3000 | level1 /3600 | attract /9000 | options /3400 | pause /3200 | round1_long /14000 | random /6000 | sound_test /1740 |
|---|---|---|---|---|---|---|---|---|
| HEAD (`e76d107`) | 2593 | 2085 | 3501 | 3383 | 1756 | 1811 | 2114 | 1738 |
| + busy bit (step 1) | 2624 | 3599 | 3515 | 3399 | 3199 | 13981 | 5999 | 1739 |
| + busy bit + interrupt entry (step 2, the dead task's tree) | 2624 | 2086 | - | - | - | - | - | - |
| + busy bit + sprite dot limit (kept) | 2624 | 3599 | 3515 | 3399 | 3199 | 13995 | 5999 | 1739 |

### Kept: YM2612 busy bit (`src/platform/io.c`, `sched.c`, `hw.h`)

`docs/hw/timing_spec_2.md` section 3.7.  A data-port write (`0xA04001`/`0xA04003` with the Z80
bus granted) sets `ym_busy_end = ceil(t / 42) * 42 + 1344`; a read of `0xA04000` returns `0x80`
while `t < ym_busy_end`, `t` taken after the 7-mclk Z80-area latency (the specification's
`t + 7 < busy_end`).  `frame_end` rebases the deadline with the CPU counter
(`io_rebase_clock`); without the rebase a write near a frame end keeps the chip busy for the
whole next frame.  The dead task's address latch and write time were state that nothing read
and were removed.

Cause it removes: the 68000-side YM write routine `0x0C998C` polls
`btst #7,(0xA04000)` at `0x0C9992` before every register write.  With bit 7 always 0 the
game's sound update ran shorter than the reference's from frame 168 on, the main loop and the
vertical interrupt met at different points, and the object state drifted (the "flying
creature" and HUD pixels of `level1`).  Tests: `tests/platform/test_sched.c` `spec2-ym-busy-*`
(no write, the 1000/2300/2407 vector, window boundary, 42-mclk rounding, both ports, word
writes and repeats, no bus, frame-end rebase).

### Discarded: phase-dependent interrupt entry cost (`hw_irq_ack` in `sched.c`)

Section 1 of the timing specification (50..59 CPU cycles by `(t / 7) mod 10`, instead of the
runtime's 44).  With it `level1` falls from 3599 to 2086 equal frames (the same loss the dead
task recorded), and `idle`'s cutscene lead does not move (27 lag frames in 2500-2759 with and
without it, reference 31).  The rule is probably right in isolation, but alone it removes a
compensation for the rules that are still missing (interrupt acceptance before the refresh
charge, status reads at `S + C`, divide/multiply costs), and cycle-exact timing is parked
unless it fixes a picture: it makes pictures worse, so `hw_irq_ack` is back to HEAD and the
four `spec2-irq-entry-*` tests and the widened `vint-once-per-frame` bound were removed with
it.  If it is revisited, it must come with items 3-6 of section 5.3 of the specification and be
judged by `./dev check-ref-pictures`.

### Added: sprite dot limit (`src/platform/vdp_render.c`)

`docs/hw/platform_spec.md` section 10.  The sprite that crosses the 320-pixel (H40) line limit
is drawn up to the limit instead of being dropped.  Found because 14 `round1_long` frames had
equal work RAM, VRAM, CRAM, VSRAM and registers at the frame end but 1-13 different pixels, and
rendering the reference's own state with our renderer reproduced exactly our pixels.  Test:
`tests/platform/test_render_sprites.c` (`./dev check-platform-render`; the old renderer fails
its first case).  `round1_long` 13981 -> 13995.
