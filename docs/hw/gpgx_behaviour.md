# Genesis Plus GX behaviour reference (Mega Drive, NTSC, Mode 5, 68000 side)

Description taken only from the Genesis Plus GX sources in `$GPGX_SRC/core` (read-only checkout at
`/nix/store/gihp2wrk7zbwsh0mqaqvb03grdz6f54w-source`). Every statement cites `file:function` and the
line number it came from, so a reader can check it. Nothing here is from general knowledge; where the
code was ambiguous the text says `UNSURE:`.

Scope: `system_hw == SYSTEM_MD`, Mode 5 (`reg[1] & 0x04`), NTSC (`vdp_pal == 0`), 68000 side, 3-button
pad. Master System / Game Gear / Sega CD / Pico / lightgun / mouse / multitap / PAL / interlace and the
Z80-side (`vdp_z80_*`, `memz80.c`) handlers are ignored.

Terminology used below is the code's: `mcycle` = one master clock tick; the 68000 is clocked at
MCLK/7, so all 68000 cycle counts in GPGX are already expressed in mcycles (one 68000 "cycle" = 7).

---

## 1. Frame schedule

Constants involved:

| constant | value | source |
| --- | --- | --- |
| `MCYCLES_PER_LINE` | 3420 | system.h:66 |
| `lines_per_frame` (NTSC) | 262 | vdp_ctrl.c:vdp_init, vdp_ctrl.c:244 |
| active lines `bitmap.viewport.h` | 224 (reg1 bit3=0) / 240 (bit3=1) | system.c:system_frame_gen, system.c:410-432 |
| `VINT_H32_MCYCLE` | 770 | vdp_ctrl.c:62 |
| `VINT_H40_MCYCLE` | 788 | vdp_ctrl.c:63 |
| `HBLANK_H32_START/END_MCYCLE` | 280 / 860 | vdp_ctrl.c:66-67 |
| `HBLANK_H40_START/END_MCYCLE` | 228 / 872 | vdp_ctrl.c:68-69 |
| `vc_table[1][0]` (NTSC, Mode 5, 224 lines), used as `vc_max` | 0xEA | vdp_ctrl.c:166-173 |

`system_frame_gen` (system.c:355-697) is the whole frame. `mcycles_vdp` is the frame-relative mcycle
count at the *start* of the line currently being executed, and `m68k.cycles` is the frame-relative
mcycle count of the 68000. Both are rebased to zero once per frame (step 17).

One frame, in order (NTSC, 224 active lines, so `h = 224`, last line index 261):

```
 1. mcycles_vdp = 0; fifo_cycles[0..3] = 0                      system.c:361-367
 2. if viewport.changed & 2: recompute h, y, w from reg[1]/reg[12]
                                                                system.c:369-443
 3. if viewport.y: blank_line(h, ...)   (first overscan line)    system.c:445-449
 4. status &= 0xFEED;  status |= 0x08                           system.c:452-455
      (clears DMA-busy/field/FIFO-full latches, then sets VBLANK)
 5. if interlaced: odd_frame ^= 1; status |= odd_frame<<4       system.c:457-463
 6. if dma_length: vdp_dma_update(0)                            system.c:465-469
 7. input_refresh()                                             system.c:471-472
 8. H-int counter: if (h_counter == 0) { h_counter = reg[10];
        hint_pending = 0x10; if (reg[0]&0x10) m68k_update_irq(4); }
    else h_counter--;                                          system.c:474-484
 9. osd_input_update()        <-- pad snapshot taken here       system.c:486-487
10. if (v_counter != h) {                                       system.c:489-515
        v_counter = h;                       // v_counter now says 224
        m68k_run(vint_cycle);                // 770 (H32) or 788 (H40)
        status |= 0x80;                      // VINT flag
        vint_pending = 0x20;
        if (reg[1] & 0x20) m68k_set_irq(6);
        Z80.irq_state = ASSERT_LINE; }
11. m68k_run(MCYCLES_PER_LINE); z80_run(MCYCLES_PER_LINE);      system.c:517-525
      (the level-6 request of step 10 is taken here, see section 2)
12. Z80.irq_state = CLEAR_LINE; mcycles_vdp = 3420;              system.c:525-534
13. line = h+1 .. 260 (do/while ++line < lines_per_frame-1):    system.c:536-574
        v_counter = line; blank_line if in overscan;
        input_refresh(); m68k_run(mcycles_vdp + 3420);
        mcycles_vdp += 3420;
14. line = 261 (the last line, handled outside the loop):       system.c:576-620
        v_counter = line;
        blank_line(...);
        h_counter = reg[10];           // H-int counter reloaded
        status &= ~0x08;               // VBLANK flag cleared
        if (dma_length) vdp_dma_update(mcycles_vdp);
        if (reg[1] & 0x40) parse_satb(-1);
        input_refresh();
        m68k_run(mcycles_vdp + 3420); mcycles_vdp += 3420;
15. line = 0 .. h-1 (active display):                           system.c:622-682
        v_counter = line;
        if (dma_length) vdp_dma_update(mcycles_vdp);
        if (!do_skip) render_line(line);        // render BEFORE the CPU runs
        input_refresh();
        if (h_counter == 0) { h_counter = reg[10]; hint_pending = 0x10;
                              if (reg[0]&0x10) m68k_update_irq(4); }
        else h_counter--;
        m68k_run(mcycles_vdp + MCYCLES_PER_LINE);
        mcycles_vdp += MCYCLES_PER_LINE;
16. viewport width change bookkeeping                            system.c:684-689
17. input_end_frame(mcycles_vdp);
    m68k.refresh_cycles -= mcycles_vdp;
    m68k.cycles         -= mcycles_vdp;
    Z80.cycles          -= mcycles_vdp;
    dma_endCycles        = 0;                                    system.c:691-696
```

Consequences worth spelling out:

* Line numbers seen in `v_counter` during one call of `system_frame_gen` are: `h` (224) for the VINT
  line, then `h+1 .. 261` (225..261), then `0 .. h-1` (0..223). `mcycles_vdp` after step 15 equals
  `262 * 3420 = 896040`, so step 17 rebases all three counters back to 0 (`system.c:692-696`). The
  68000 counter therefore restarts every frame at the same place, and `m68k.cycles % 3420` is the
  offset within the current scanline.
* Active display is `v_counter < bitmap.viewport.h`; everything else is blanking/overscan
  (`system.c:682`). Nothing is rendered for lines 224..261.
* `status` bit 3 (VBLANK) is a latch, not a function of `v_counter`: it is set at step 4
  (`system.c:455`) and cleared at the start of line 261 (`system.c:589`). Step 4's mask `0xFEED`
  leaves bit 3 alone (`system.c:452`).
* `render_line` runs before that line's `m68k_run`, so a line is drawn from the register state left by
  the previous line's CPU time (`system.c:637-667`). Register writes checked against
  `cycles <= mcycles_vdp + 860` can re-render the current line (vdp_ctrl.c:vdp_reg_w, e.g.
  vdp_ctrl.c:1937-1942, 2321-2326).
* `osd_input_update()` is called once per frame, in blanking, before the VINT delay, and it is the only
  place the frontend is asked for pad data (`system.c:486-487`; the symbol is a frontend macro, e.g.
  sdl/osd.h:19). `input_refresh()` (input_hw/input.c:460-480) does *not* read pads; it only bumps the
  6-button timeout, so for a 3-button pad nothing happens there.
* `h_counter` (register 10) is reloaded once at line 261 (`system.c:586`) and then used on every line
  0..h-1 plus once at step 8. It is decremented once per active line; when it reaches 0 the H
  interrupt is re-armed for the next line (`system.c:646-664`). If `reg[10] == 0` the H interrupt is
  raised on every active line.
* The VINT flag and level-6 request are *not* produced at the start of the frame; they are produced
  `vint_cycle` (770/788) mcycles after `v_counter` became 224 (`system.c:490-511`). The guard
  `v_counter != h` means the very first frame after `vdp_reset` (where `v_counter` is already `h`,
  vdp_ctrl.c:338) suppresses VINT (`system.c:489`).

---

## 2. 68000 interrupt handling

State variables: `vint_pending` (0 or 0x20) and `hint_pending` (0 or 0x10), both in vdp_ctrl.c:77-78,
declared with the comment `0= Line interrupt is pending` / `1= Frame interrupt is pending`. The core
keeps a single 68000 IPL in `CPU_INT_LEVEL` (m68kcpu.h, bits 10-8 of the SR image).

Setting the level:

* `m68k_update_irq(mask)` = `CPU_INT_LEVEL |= mask << 8` (m68k/m68kcpu.c:201-209). It ORs, so a level-4
  request cannot lower a level 6 already present.
* `m68k_set_irq(level)` = `CPU_INT_LEVEL = level << 8` (m68k/m68kcpu.c:211-219). It replaces the level,
  so `m68k_set_irq(0)` removes any request.
* `m68k_set_irq_delay(level)` (m68k/m68kcpu.c:222-255): if not already inside a delayed IRQ and the
  current instruction is not `MOVE.L` (opcode high nibble 0x2), it charges the current instruction's
  full cost `CYC_INSTRUCTION[REG_IR]`, fetches and executes exactly one more instruction, then sets
  `CPU_INT_LEVEL` and calls `m68ki_check_interrupts()` immediately (m68kcpu.c:230-254).

Who calls them (NTSC/Mode 5 path only):

| event | code | level | source |
| --- | --- | --- | --- |
| VINT point reached | `vint_pending = 0x20; if (reg[1]&0x20) m68k_set_irq(6)` | 6 | system.c:506-511 |
| H counter hit 0 | `hint_pending = 0x10; if (reg[0]&0x10) m68k_update_irq(4)` | 4 (OR) | system.c:646-659, also 475-483 (once per frame at step 8) |
| write reg 0, bit 4 changed | see below | 6 / 4 / 0 | vdp_ctrl.c:1596-1615 |
| write reg 1, bit 5 changed | see below | 6 (delayed) / 4 / 0 | vdp_ctrl.c:1766-1781 |
| IRQ acknowledge | see below | 4 or 0 | vdp_ctrl.c:1531-1572 |

So: the *pending* flags record what happened; the *enables* are `reg[0]` bit 4 (line) and `reg[1]`
bit 5 (frame). A pending flag alone never raises a level: a level is raised when the event is generated
(and only if the matching enable is set), or when the enable is switched on while the matching pending
flag is still set (the register-write paths in the table above).

`vdp_68k_irq_ack(int_level)` (vdp_ctrl.c:1531-1572), called by the core when the 68000 accepts:

```
if (reg[1] & vint_pending) {          // i.e. bit5 of reg1 set AND vint_pending == 0x20
    vint_pending = 0; status &= ~0x80;
    if (reg[0] & hint_pending) m68k_set_irq(4); else m68k_set_irq(0);
} else {
    hint_pending = 0;
    m68k_set_irq(0);
}
return M68K_INT_ACK_AUTOVECTOR;
```

It always returns the autovector, so the 68000 uses vector number `24 + level` (m68kcpu.h:38, 1406),
i.e. vector number 30 / table offset 0x78 for level 6 and number 28 / offset 0x70 for level 4. Note
that VINT has priority, that clearing VINT falls back to level 4 if a line IRQ is still pending and
enabled, and that acknowledging VINT does not clear `hint_pending`.

When the CPU actually takes it: `m68ki_check_interrupts()` is
`if (CPU_INT_LEVEL > FLAG_INT_MASK) m68ki_exception_interrupt(CPU_INT_LEVEL>>8)`
(m68kcpu.h:1435-1439). It is called from exactly three places in the 68000 build:

* at the top of every `m68k_run()` (m68k/m68kcpu.c:266), before the instruction loop;
* from `m68ki_set_sr()` (m68kcpu.h:1199-1209), which the generated opcode handlers call for every
  instruction that loads the SR: `ANDI/ORI/EORI to SR`, `MOVE to SR`, `RTE` and `STOP`
  (m68kops.h:3533, 9292, 18659, 14857-14977, 19921, 21163). In particular an `RTE` immediately
  re-checks for a still-pending lower level, so a pending H-int can be taken from the RTE itself;
* at the end of `m68k_set_irq_delay()` (m68kcpu.c:254).

It is *not* called after each instruction. A level raised in the middle of a line is therefore taken at
the start of the next `m68k_run` call for that frame position: for VINT this is the run of step 11
(`system.c:518`), i.e. immediately after the flag/L6 request, with 770/788 mcycles of the line already
consumed. There is one `m68k_run` per scanline in the frame function, so an H-int raised at the top of
line N is normally serviced on the same line (step 15 runs the CPU after the H-int check), but any
level raised by a VDP register write during a line is only picked up at the next line's `m68k_run`
(or immediately on the next SR write).

Exception entry (m68kcpu.h:1390-1433): the stopped state is cleared unless HALT/WAIT is held
(1398-1403), autovector `24+level` is used, SR is saved with trace cleared and supervisor set, the
interrupt mask `FLAG_INT_MASK` is set to `level<<8` (so the same and lower levels are masked), the
vector is fetched from `vector<<2` (falling back to the uninitialised-interrupt vector if the entry is
0), a 3-word frame (PC, SR) is pushed, and the interrupt costs
`m68ki_cycle_interrupts[(m68k.cycles / 7) % 10]` mcycles (m68kcpu.h:1431).

Writing VDP register 0 (vdp_ctrl.c:vdp_reg_w, vdp_ctrl.c:1593-1669):

```
r = d ^ reg[0]; reg[0] = d;
if (r & hint_pending) {              // only when bit 4 actually changed
    if (reg[1] & vint_pending) set_irq_line(6);
    else if (d & 0x10)         set_irq_line_delay(4);
    else                       set_irq_line(0);
}
```

Writing VDP register 1 (vdp_ctrl.c:1671-1781), same pattern for bit 5:

```
r = d ^ reg[1]; reg[1] = d;
if (r & vint_pending) {              // only when bit 5 actually changed
    if (d & 0x20)              set_irq_line_delay(6);
    else if (reg[0] & hint_pending) set_irq_line(4);
    else                       set_irq_line(0);
}
```

`set_irq_line` = `m68k_set_irq`, `set_irq_line_delay` = `m68k_set_irq_delay`, chosen at
vdp_ctrl.c:247-252. So enabling an interrupt while its pending flag is set raises the level (through the
delayed path for bit 5 of reg 1 and for an enabled line IRQ); disabling it drops the level to 0 (or to
4 if the other source is still pending and enabled).

---

## 3. VDP status register read

`vdp_68k_ctrl_r(cycles)` (vdp_ctrl.c:1266-1337) is reached from `vdp_read_word` 0xC00004-0xC00007
(mem68k.c:1428-1437, `address & 0xFC == 0x04`) and from `vdp_read_byte` 0xC00004/0xC00005
(mem68k.c:1376-1390). The word read masks the result to 10 bits (`& 0x3FF`) and ORs the upper six bits
from the prefetched instruction word at `m68k.pc`; the even byte read returns `(status >> 8) & 3` and
ORs `prefetch & 0xFC`; the odd byte read returns `status & 0xFF` (mem68k.c:1378-1389, 1430-1436).

Bit meanings, from the comment block at vdp_ctrl.c:1250-1265 and the code:

| bit | meaning | how it is produced in `vdp_68k_ctrl_r` |
| --- | --- | --- |
| 0 | NTSC(0)/PAL(1) | static `status` bit, `status = vdp_pal` at reset (vdp_ctrl.c:319-322) |
| 1 | DMA busy | latched `status` mask 0x02; cleared here when `!dma_length && cycles >= dma_endCycles` (vdp_ctrl.c:1273-1282) |
| 2 | H blanking | computed: `(cycles - mcycles_vdp) >= hblank_start_cycle && < hblank_end_cycle` (vdp_ctrl.c:1327-1331) |
| 3 | V blanking | latched `status` mask 0x08, set/cleared by the frame code (section 1); forced to 1 when display is off (`!(reg[1]&0x40)`) (vdp_ctrl.c:1307-1311) |
| 4 | odd field | latched `status` mask 0x10; only ever set by the interlaced path (system.c:457-463), so 0 in NTSC non-interlaced |
| 5 | sprite collision | latched `status` mask 0x20, set by the renderer (vdp_render.c:445-446) |
| 6 | sprite overflow | latched `status` mask 0x40, set while parsing the SAT when the per-line sprite list is already full (vdp_render.c:4513-4516) |
| 7 | V interrupt flag | latched `status` mask 0x80, set at the VINT point (system.c:503); this read additionally *computes* it as shown below |
| 8 | FIFO full | computed from `fifo_cycles` (vdp_ctrl.c:1300-1305) |
| 9 | FIFO empty | computed from `fifo_cycles` (vdp_ctrl.c:1293-1298) |
| 10-15 | open bus | not part of the status word: `vdp_read_word` replaces them with prefetch data (mem68k.c:1430-1436) |

Order of operations:

1. `cycles += m68k_cycles()` (vdp_ctrl.c:1271). `m68k_cycles()` returns `CYC_INSTRUCTION[REG_IR]`, the
   full cost of the instruction in progress (m68k/m68kcpu.c:321-324), so `cycles` here means "value
   `m68k.cycles` will have when this instruction finishes".
2. DMA-busy clear as above (vdp_ctrl.c:1273-1282).
3. `temp = status` (1285), `pending = 0` (1288), `status &= 0xFF9F` (1291) — the read clears SOVR and
   SCOL in the latched register, and it resets the two-word control-port state machine.
4. FIFO bits, using the *absolute* frame cycles: if `cycles >= fifo_cycles[(fifo_idx+3)&3]` set 0x200
   (empty); else if `cycles < fifo_cycles[fifo_idx]` set 0x100 (full) (1293-1305).
5. Display off (reg1 bit6 clear) forces bit 3 (1307-1311).
6. `cycles -= mcycles_vdp` — from here on `cycles` is the offset within the current line (1314).
7. VINT bit: if `v_counter == bitmap.viewport.h && cycles >= vint_cycle` and `Z80.irq_state !=
   ASSERT_LINE`, set 0x80 in the returned value (1316-1325). The Z80 line is used as a proxy for
   "VINT has not already been acknowledged this frame" because `system_frame_gen` asserts it at the
   VINT point and clears it at the end of that line (system.c:514, 525).
8. HBLANK bit as in the table (1327-1331).

The returned value is therefore *not* a plain copy of `status`: bits 2 and 7 are computed from the cycle
count, bits 8/9 from the FIFO ring, and bits 1/3 can be modified. Side effects of any status read: the
pending control-word latch is cleared and the SOVR/SCOL latches are cleared. Bit 7 in `status` itself
is *not* cleared here (contrast the Z80 status read, vdp_ctrl.c:1383-1391 and 1437-1438, which
clears bits 7, 5 and 6 (`status &= 0xFF1F`) and also clears `hint_pending`/`vint_pending`).

FIFO timing background: `fifo_cycles[]` are absolute frame cycles at which each of the 4 ring entries
will have been consumed; they are filled in by data-port writes during active display
(vdp_ctrl.c:2483-2511) and reset to 0 at the start of the frame (system.c:363-367), so outside active
display the FIFO always reports empty.

---

## 4. HV counter read

`vdp_hvc_r(cycles)` (vdp_ctrl.c:1453-1512) is reached from 0xC00008/0xC0000C word reads
(mem68k.c:1439-1443) and from byte reads of 0xC00008/09 and 0xC0000C/0D (mem68k.c:1392-1402). It is
also used internally to fill `hvc_latch` (vdp_ctrl.c:1658, 1860).

Argument is `m68k.cycles` (frame-relative, not instruction-adjusted).

Algorithm:

```
data = hvc_latch;
if (data) {                                  // latch armed (reg0 bit1 written 1, or reset value)
    if (reg[1] & 0x04) return data & 0xffff;  // Mode 5: both H and V frozen
    data &= 0xff;                             // Mode 4: only H frozen
} else {
    data = hctab[cycles % MCYCLES_PER_LINE];  // H counter, 8 bits
}
vc = v_counter;
if ((cycles - mcycles_vdp) >= MCYCLES_PER_LINE) vc = (vc + 1) % lines_per_frame;
if (vc > vc_max) vc -= lines_per_frame;      // V counter overflow wrap
if (interlaced) { vc <<= im2_flag; vc = (vc & ~1) | ((vc >> 8) & 1); }
data |= (vc & 0xff) << 8;                    // V in MSB, H in LSB
```

So a word read at 0xC00008 in NTSC H40 Mode 5 returns `(V << 8) | cycle2hc40[m68k.cycles % 3420]`,
and in H32 `(V << 8) | cycle2hc32[m68k.cycles % 3420]`. `v_counter` is the line number as set by
`system_frame_gen` (section 1), with the `+1` correction applied when the read happens in the part of
the call that already belongs to the next line, and the `vc > vc_max` subtraction producing the
documented non-linear V values.

The two lookup tables are `cycle2hc32[3420]` (hvc.h:174) and `cycle2hc40[3420]` (hvc.h:415); both have
exactly one entry per master clock of a line and are indexed by `cycles % 3420`. Selection
`hctab = cycle2hc32` or `cycle2hc40` happens when register 12 bit 0 is written
(vdp_ctrl.c:2125-2126, 2152-2153) and defaults to `cycle2hc32` at reset (vdp_ctrl.c:336). Measured from
the tables: in H32 the value advances one count every 20 master cycles over the 171 counts
0x85..0x93, 0xE9..0xFF, 0x00..0x84 (wrap 0xFF->0x00 at offset 760) — 3420/20 = 171; in H40 it advances
every 16 master cycles through 0xA5..0xB5, has single 8-cycle counts 0xB6 and 0xE4, then
0xE5..0xFF/0x00..0xA4 with 17..20-cycle counts in the HSYNC-low region (the comment at hvc.h:146-170
explains the H32 MCLK/10 vs H40 EDCLK/2 dot clocks and the MCLK/10..MCLK/8 EDCLK variation). Values
0x00-0x93 (H32) / 0x00-0xB6 (H40) are the active-display range; the H counter jumps over the unused
range instead of counting through it.

`hvc_latch` at reset is 0x10000 (vdp_ctrl.c:335), i.e. the latch is armed and, because Mode 5 is not
selected yet, only the H half is taken from it (so H reads 0 and V still runs); enabling Mode 5 clears it (vdp_ctrl.c:1853-1861) and re-latches it
only if reg[0] bit 1 is set. Writing reg[0] bit 1 = 1 latches `vdp_hvc_r(cycles) | 0x10000`, writing 0
releases it (vdp_ctrl.c:1646-1667).

---

## 5. VDP control port and data port writes

Register/port decode: 0xC00000-0xC00003 data port, 0xC00004-0xC00007 control port,
0xC00008-0xC0000B HV counter, 0xC00010/14 PSG (odd byte), 0xC00018 unused, 0xC0001C test register; the
same 32-byte block is mirrored over 0xC00000-0xC0FFFF and again at 0xC80000, 0xD00000, 0xD80000
(mem68k.c:vdp_read_byte 1362-1417, vdp_read_word 1419-1456, vdp_write_byte 1458-1504,
vdp_write_word 1506-1547; block mapping genesis.c:92-101). A byte write to either port duplicates the
byte into both halves of the 16-bit word (mem68k.c:1464, 1470; 1506 path passes the word as-is).

### 5.1 Control port state machine (`vdp_68k_ctrl_w`, vdp_ctrl.c:809-948)

Two-word sequence. `pending` is 0 or non-zero (set to `reg[1] & 4`, i.e. 4, only in Mode 5).

```
first word (pending == 0):
  if (dma_length && dma_type < 2) { cached_write = data; return; }   // 814-826: long write split
  addr = addr_latch | (data & 0x3FFF);
  code = (code & 0x3C) | ((data >> 14) & 0x03);      // CD0-CD1 = bits 15-14
  if ((data & 0xC000) == 0x8000) {
      vdp_reg_w((data >> 8) & 0x1F, data & 0xFF, m68k.cycles);        // register write
  } else {
      pending = reg[1] & 4;                                          // arm second word (Mode 5)
  }

second word (pending != 0):
  pending = 0;
  addr_latch = (data & 3) << 14;                     // A15:A14
  addr = addr_latch | (addr & 0x3FFF);
  code = (code & 0x03) | ((data >> 2) & 0x3C);       // CD2-CD5 = bits 5-2
  if (code & 0x20) { ...DMA... }                     // CD5
```

Finally `fifo_byte_access = (code & 0x06) ? 0 : 1` (vdp_ctrl.c:947): a VRAM access needs two FIFO
slots, CRAM/VSRAM one.

Register write detection is therefore *only* `(data & 0xC000) == 0x8000` in the first-word state; the
register index is bits 12-8 and the value bits 7-0. `addr_latch` survives between command words and
holds A15:A14 only.

The "long-word write split" case: while a 68000-bus DMA (`dma_type < 2`) is running the CPU is frozen,
so a second control word written by the same `MOVE.L` is stashed in `cached_write` and replayed when the
DMA finishes (vdp_ctrl.c:814-826, 791-796).

### 5.2 Register writes (`vdp_reg_w`, vdp_ctrl.c:1579-2231)

`reg[r] = d` for every register (default case 2225-2229), register 15 is stored the same way and is used
as the auto-increment value. Registers 11-23 are ignored when Mode 5 is off
(vdp_ctrl.c:1585-1589). Only a handful matter for a native port: reg 0 (interrupt enables, palette
select, HVC latch), reg 1 (Mode 5, display enable, DMA enable, VINT enable, 224/240 lines, sprite
size), reg 2-5, 7, 10-13, 15-17, 19-23 (DMA). Side effects that touch timing/state are described in
sections 1-4 and 5.5.

### 5.3 Data port writes (`vdp_68k_data_w_m5`, vdp_ctrl.c:2478-2534)

```
pending = 0;                                    // a data write also disarms the command latch
if (!(status & 8) && (reg[1] & 0x40)) {         // active display only
    cycles = m68k.cycles;
    if (cycles < fifo_cycles[(fifo_idx+3)&3]) {
        if (cycles < fifo_cycles[fifo_idx])
            m68k.cycles = ((fifo_cycles[fifo_idx] + 6) / 7) * 7;   // FIFO full: CPU stalls
        cycles = fifo_cycles[(fifo_idx+3)&3];
    }
    cycles -= mcycles_vdp;
    while (cycles >= fifo_timing[slot]) slot++;  // next free VDP access slot
    fifo_cycles[fifo_idx] = mcycles_vdp + fifo_timing[slot + fifo_byte_access];
}
vdp_bus_w(data);
if (dmafill) { dma_length = (reg[20]<<8)|reg[19]; if (!dma_length) dma_length = 0x10000;
               vdp_dma_update(m68k.cycles); dmafill = 0; }
```

`fifo_timing` is `fifo_timing_h32`/`fifo_timing_h40` (vdp_ctrl.c:176-190), a list of VDP access-slot
offsets within the line, selected by register 12 bit 0 (vdp_ctrl.c:2135, 2162).

`vdp_bus_w` (vdp_ctrl.c:2236-2377) does the actual store, keyed on `code & 0x0F`:

* `0x01` VRAM: `index = addr & 0xFFFE`; the word is byte-swapped when `addr & 1`
  (`data = (data>>8) | (data<<8)`); the internal SAT copy at `sat[]` is updated when the address hits
  the SAT window; VRAM is written and the pattern cache marked dirty only if the word differs.
* `0x03` CRAM: `*(uint16*)&cram[addr & 0x7E] = pack(data)` with
  `pack = ((d & 0xE00)>>3) | ((d & 0x0E0)>>2) | ((d & 0x00E)>>1)` — i.e. the 9-bit `BBBGGGRRR` value
  from bus bits `BBB0 GGG0 RRR0`; palette entry 0 of a palette is not used for rendering, and writing
  the backdrop index re-maps colour 0.
* `0x05` VSRAM: `*(uint16*)&vsram[addr & 0x7E] = data` — no mask on write (reads mask with 0x7FF,
  see 5.4).
* anything else: ignored.

Then `addr += reg[15]` for every case (vdp_ctrl.c:2375-2376). Auto-increment is the raw register value,
added with no `+1`, so `reg[15] == 0` means the address does not move.

### 5.4 Data port reads (`vdp_68k_data_r_m5`, vdp_ctrl.c:2551-2662)

`pending = 0`, then `switch (code & 0x1F)`:

* `0x00` VRAM: `data = *(uint16*)&vram[addr & 0xFFFE]`.
* `0x04` VSRAM: index `addr & 0x7E`, wrapped to 0 when `index >= 0x50`; `data = vsram[index] & 0x7FF`,
  with the unused upper bits taken from `fifo[fifo_idx]`.
* `0x08` CRAM: `data = cram[addr & 0x7E]`, unpacked to `BBB0GGG0RRR0`
  (`((d & 0x1C0)<<3) | ((d & 0x038)<<2) | ((d & 0x007)<<1)`), unused bits from `fifo[fifo_idx]`.
* `0x0C` undocumented 8-bit VRAM read: one byte from `addr ^ 1`, upper bits from `fifo[fifo_idx]`.
* anything else: 0.

Then `addr += reg[15]` and the value is returned. Note there is no `+1` on top of `reg[15]` here either
(contrast the Mode 4 handler at vdp_ctrl.c:2545 which uses `reg[15]+1`). A *byte* read of the data port
calls this function once per byte (mem68k.c:1368, 1373), so a `move.b` performs two reads and advances
`addr` twice.

### 5.5 DMA

Trigger: the second control word sets CD5 (`code & 0x20`) and DMA is enabled (`reg[1] & 0x10`)
(vdp_ctrl.c:856-936). `reg[23] >> 6` picks the type; `reg[19..20]` is the length, `reg[21..22]` the
source address, `reg[23]` the source page:

| `reg[23]>>6` | type | code action |
| --- | --- | --- |
| 2 | fill | `dma_type = 2; dmafill = 1; status \|= 2; dma_endCycles = 0xffffffff;` deferred until the next data-port write (867-879, 2516-2533) |
| 3 | copy | `dma_type = 3; dma_length = (reg[20]<<8)\|reg[19]`, 0 -> 0x10000; `dma_src = (reg[22]<<8)\|reg[21]`; `vdp_dma_update(m68k.cycles)` (881-901) |
| 0 or 1 | 68000 -> VDP | `dma_type = (code & 0x06) ? 0 : 1`; same length/source load; `vdp_dma_update(m68k.cycles)` (903-933) |

`dma_type` distinguishes destination: 0 = CRAM/VSRAM (one access per word), 1 = VRAM (two accesses per
word), 2 = fill, 3 = copy. The 68k-bus source is `(reg[23] << 17) | (dma_src << 1)` and is wrapped to a
128 KiB DMA window after every read: `source = (reg[23] << 17) | (source & 0x1FFFF)`
(vdp_ctrl.c:3096-3114). `dma_func[reg[23] >> 4]` selects external ROM area (0x0-0x3), work RAM / I/O
(0x4-0x7), fill (0x8-0xB) or copy (0xC-0xF) (vdp_ctrl.c:201-214); inside the I/O variant the Z80 area
returns 0xFFFF when `zstate == 3` (68000 owns the bus) and work-RAM content otherwise
(`data = ((zstate ^ 3) ? work_ram[source & 0xFFFF] : 0xFFFF)`, vdp_ctrl.c:3164-3169), 0xA10000-0xA1001F
returns the I/O chip byte duplicated into both halves (vdp_ctrl.c:3171-3178), and every other address
under 0xA20000 reads work RAM (vdp_ctrl.c:3180-3184).

`vdp_dma_update(cycles)` (vdp_ctrl.c:665-802):

```
rate = dma_timing[(status & 8) || !(reg[1] & 0x40)][reg[12] & 1];   // [blank][H40]
rate >>= (dma_type & 1);                       // VRAM-dest and copy need 2 slots per unit
if (dma_type == 0) { if (rate == 166) rate = 161; else if (rate == 204) rate = 198; }
else if (dmafill)   cycles += 2 * (MCYCLES_PER_LINE / rate);
if (status & 8) dma_cycles = ((lines_per_frame - h - 1) * 3420) - cycles;
else            dma_cycles = (mcycles_vdp + 3420) - cycles;
dma_bytes = (dma_cycles * rate) / 3420;
if (dma_length < dma_bytes) { dma_bytes = dma_length; dma_cycles = (dma_bytes*3420)/rate; }
dma_endCycles = cycles + dma_cycles;
if (dma_type < 2) { m68k.cycles = dma_endCycles;
                    if (zstate & 4) Z80.cycles = dma_endCycles; }
else              status |= 2;
if (dma_bytes) { dma_length -= dma_bytes; dma_func[reg[23]>>4](dma_bytes);
                 if (!dma_length) { reg21/22 = reg21+reg22<<8 + reg19+reg20<<8; reg[19]=reg[20]=0;
                                    replay cached_write; zstate &= ~4; } }
```

The timing table is `dma_timing[2][2] = {{16,18},{166,204}}` (vdp_ctrl.c:192-198), i.e.

| display state | H32 | H40 |
| --- | --- | --- |
| active display | 16 | 18 |
| vertical blanking, or display disabled by reg 1 bit 6 | 166 | 204 |

with the documented per-line transfer counts in the comment at vdp_ctrl.c:669-691 (68K->VDP 16/166 for
32-cell and 18/204 for 40-cell active/blank, fill 15/165 and 17/203, copy 8/83 and 9/102). The copy
numbers are the base numbers halved by the `rate >>= (dma_type & 1)` step (vdp_ctrl.c:694-695), the
fill numbers are the base numbers minus one slot because of the initial data-port write
(vdp_ctrl.c:704-708), and for a 68K->VDP transfer to CRAM/VSRAM the count is in words rather than
bytes (vdp_ctrl.c:689-691).
Because `status & 8` is set during vertical blanking, one `vdp_dma_update` call at the start of blanking
computes a budget for the whole blanking period (`(262 - h - 1) * 3420 - cycles`).

Stealing cycles: for 68000-bus DMA (`dma_type < 2`) the CPU counter is simply forced to `dma_endCycles`
— the 68000 does not run during the transfer, and `m68k_run` returns immediately while
`m68k.cycles >= cycles` (m68k/m68kcpu.c:260-263). Fill and copy (`dma_type >= 2`) do not freeze the CPU;
they only set the DMA-busy latch, which a status read clears once `!dma_length && cycles >=
dma_endCycles` (vdp_ctrl.c:1273-1282). Address register updates at the end of a transfer: the source
pointer is written back to `dma_src` (`(source >> 1) & 0xffff`, vdp_ctrl.c:3122, 3150, 3198; copy uses
`dma_src = source` without masking, vdp_ctrl.c:3240), and when the length reaches 0 both registers 19-20
are zeroed and registers 21-22 are set to the sum `reg[21]+reg[22]<<8 + reg[19]+reg[20]<<8` of the
original values (vdp_ctrl.c:780-790). Fill and copy advance the destination `addr` by `reg[15]` per
byte (vdp_ctrl.c:3235, 3273).

---

## 6. Controller ports and system I/O

`io_reg[0x10]` (io_ctrl.c:54) mirrors the I/O chip registers; the 68000 reaches them through
`ctrl_io_read/write_byte/word` at 0xA10000-0xA1001F, offset `(address >> 1) & 0x0F`
(mem68k.c:324-335, 492-503, 640-650, 1006-1015).

Version register 0xA10001 (offset 0):

```
io_reg[0] = region_code | (config.bios & 1);          io_ctrl.c:296
if (system_hw != SYSTEM_MCD) io_reg[0] |= 0x20;       io_ctrl.c:313-317
```

with `REGION_USA = 0x80` (io_ctrl.h:50) and `region_code` defaulting to `REGION_USA` (io_ctrl.c:56).
For a USA NTSC console without Sega CD and without a loaded boot ROM (`config.bios & 1 == 0`, the same
bit that arms TMSS locking at genesis.c:313 and gates the boot-ROM bank switch at 0xA14100) the byte
reads back **0xA0**: bit 7 = 1 (overseas), bit 6 = 0 (NTSC), bit 5 = 1 (no CD), bits 4-0 = 0.
`state.c:110` restores the same value with the 0x20 bit made explicit.

Data ports 0xA10003 (port A) and 0xA10005 (port B), offsets 1 and 2:

* Write (`io_68k_write`, io_ctrl.c:374-395): `io_reg[offset] = data;` then
  `port[offset-1].data_w(data, io_reg[offset+3])` — i.e. the value plus the matching **control**
  register (offset+3) is handed to the pad handler.
* Read (`io_68k_read`, io_ctrl.c:451-479):
  `mask = 0x80 | io_reg[offset+3]; return (io_reg[offset] & mask) | (data_r() & ~mask);`
  Bits whose control-register bit says "output" return the last value written; bit 7 always comes from
  the written data register; everything else comes from the pad.

Control ports 0xA10009 (port A ctrl, offset 4) and 0xA1000B (port B ctrl, offset 5)
(io_ctrl.c:397-417): `io_reg[offset] = data` and, if the value changed, the pad handler is re-notified
with `port[offset-4].data_w(io_reg[offset-3], data)`. Reset value is 0x00 (io_ctrl.c:296-311), i.e. all
pins inputs, TH pulled high. Bit layout used by the pad code: bit 6 = TH direction (1 = output),
bits 5-0 = TR/TL/D3-D2-D1-D0 direction, bit 7 = /HL output control.

3-button pad. `gamepad_1_write`/`gamepad_2_write` (input_hw/gamepad.c:238-246) call `gamepad_write`
(gamepad.c:183-222). For a pad whose device is not `DEVICE_PAD6B` the pulse `Counter` never changes
(it is only incremented for `DEVICE_PAD6B` at gamepad.c:195-203), so only steps 0 and 1 exist.
`gamepad_read` (gamepad.c:100-181):

```
data = State | 0x3F;                       // State is 0x40 (TH high) or 0x00
step = Counter | (data >> 6);              // 0 or 1 for a 3-button pad
if (cycles < Latency) step &= ~1;          // TH switching latency, 172 mcycles (gamepad.c:213-217)
if (step & 1)  data &= ~(pad & 0x3F);                                  // TH = 1
else           data &= ~((pad & 0x03) | ((pad >> 2) & 0x30) | 0x0C);   // TH = 0
```

with `pad = input.pad[port]` and the button bits (input_hw/input.h:80-91): `INPUT_START` 0x0080,
`INPUT_A` 0x0040, `INPUT_C` 0x0020, `INPUT_B` 0x0010, `INPUT_RIGHT` 0x0008, `INPUT_LEFT` 0x0004,
`INPUT_DOWN` 0x0002, `INPUT_UP` 0x0001.

Resulting byte in each TH state (D7 from the written data register bit 7, D6 = TH, all buttons active
low):

| TH | D7 | D6 | D5 | D4 | D3 | D2 | D1 | D0 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | written bit7 | 1 | C | B | Right | Left | Down | Up |
| 0 | written bit7 | 0 | Start | A | 0 | 0 | Down | Up |

D7 is 0 from the pad side (`State` only carries bit 6) and comes from `io_reg[data port]` because the
read mask always includes 0x80 (io_ctrl.c:469). When the control register has bit 6 = 0 (TH an input)
`gamepad_write` takes the `else` branch and forces `data = 0x40`, so D6 reads 1 (gamepad.c:205-221);
conversely with bit 6 = 1 D6 returns the value written to the data port (io_ctrl.c:469-471).

When the pad is sampled: `input.pad[]` is filled by the frontend hook `osd_input_update()`, called once
per frame from `system_frame_gen` at `system.c:487` (section 1, step 9). `gamepad_read` re-reads
`input.pad[port]` on every register read, so all reads within one frame see the same snapshot.
`gamepad_refresh` (gamepad.c:76-84) only resets the 6-button counter after 25 frames of inactivity and
is a no-op for a 3-button pad; `gamepad_end_frame` (gamepad.c:86-98) decays the TH latency.
`UNSURE:` the actual frontend implementation of `osd_input_update` (which the oracle harness provides)
was not read; only its call site in the core is described here.

---

## 7. Z80 bus control as seen by the 68000

State is `zstate` (genesis.c:307 sets it to 0 at reset). Bit 1 = the 68000 wrote 1 to the ZBUSREQ
register; bit 0 = the 68000 wrote 1 to the ZRESET register (meaning Z80 out of reset). The 68000 only
gets access to the Z80 bus in the combination `zstate == 3`.

Register 0xA11100 (ZBUSREQ), read (mem68k.c:ctrl_io_read_byte, case 0x11, 337-355):

```
address = m68k.pc;                       // open bus source is the prefetched instruction word
byte = READ_BYTE(m68k.memory_map[(address>>16)&0xff].base, address & 0xffff);
if (zstate == 3) return byte & 0xFE;     // D0 = 0: bus granted
else             return byte | 0x01;     // D0 = 1: not granted
```

so **D0** is the only defined bit (0 = bus granted, 1 = not granted) and **D1-D7 come from the
prefetched instruction word at PC**, not from the I/O chip. An odd-address byte read falls through to
`m68k_read_bus_8` (354). The word read (mem68k.c:506-520) is the same with D8: prefetch word with bit 8
cleared when `zstate == 3`, set otherwise; bits other than D8 come from the prefetch word.

Register 0xA11100, write (mem68k.c:652-661): even byte -> `gen_zbusreq_w(data & 1, m68k.cycles)`, odd
byte ignored; word write -> `gen_zbusreq_w((data >> 8) & 1, m68k.cycles)` (mem68k.c:1017-1021).

Register 0xA11200 (ZRESET), read: no handler — case 0x12 returns `m68k_read_bus_8`/`m68k_read_bus_16`
(mem68k.c:476-483, 619-627), i.e. the prefetch word at PC with no defined bits. Write: even byte ->
`gen_zreset_w(data & 1, m68k.cycles)`, word -> `gen_zreset_w((data >> 8) & 1, ...)`
(mem68k.c:663-672, 1023-1027).

`gen_zbusreq_w(data, cycles)` (genesis.c:471-509):

* `data != 0`: if `zstate == 1` first `z80_run(cycles)` to resynchronise, then replace the
  `m68k.memory_map[0xa0]` handlers with `z80_read_byte/word` and `z80_write_byte/word`; then
  `zstate |= 2`.
* `data == 0`: if `zstate == 3`, set `Z80.cycles = ((cycles + 14) / 15) * 15` (keeps the Z80 counter a
  multiple of 15) and restore the closed-bus handlers (`m68k_read_bus_*` for reads, `m68k_unused_*_w`
  for writes); then `zstate &= 1`.

`gen_zreset_w(data, cycles)` (genesis.c:511-568):

* `data != 0` ("ZRESET released"): if `zstate == 0` -> resync Z80 cycles, `z80_reset()`, `fm_reset()`;
  else if `zstate == 2` -> install the `z80_read_byte`/`z80_write_byte` handlers, `z80_reset()`,
  `fm_reset()`; then `zstate |= 1`.
* `data == 0` ("ZRESET asserted"): if `zstate == 1` -> `z80_run(cycles)`; else if `zstate == 3` ->
  restore the closed-bus handlers; `fm_reset(cycles)`; then `zstate &= 2`.

So the 68000 can only touch 0xA00000-0xA0FFFF when both registers have been written 1 (state 3), and
the write to 0xA11100 must come first while the Z80 is out of reset (state 1 -> 3) or the write to
0xA11200 second (state 2 -> 3).

0xA00000-0xA0FFFF access while `zstate == 3` — `z80_read_byte` (mem68k.c:141-168) and `z80_write_byte`
(mem68k.c:176-219). Both first charge 7 mcycles to `m68k.cycles` (the Z80 bus latency,
mem68k.c:143-144, 178-179), then switch on `(address >> 13) & 3`:

| `(addr>>13)&3` | address range (offset in 0xA0xxxx) | read | write |
| --- | --- | --- | --- |
| 0, 1 | 0x0000-0x3FFF, 0x8000-0xBFFF | `zram[address & 0x1FFF]` (8 KiB mirrored) | `zram[address & 0x1FFF] = data` |
| 2 | 0x4000-0x5FFF, 0xC000-0xDFFF | `fm_read(m68k.cycles, address & 3)` | `fm_write(m68k.cycles, address & 3, data)` |
| 3 | 0x6000-0x7FFF, 0xE000-0xFFFF | `(address & 0xFF00) == 0x7F00` -> lockup; else `m68k_read_bus_8(address) \| 0xFF` | `(address>>8)&0x7F == 0x60` -> `gen_zbank_w(data & 1)`; `== 0x7F` -> lockup; else ignored |

YM2612 status read: `fm_read` is `YM2612_Read` (sound/sound.c:133-153). It synchronises the chip with
the 68000 and returns the YM2612 status byte, with bit 7 forced to 1 while the busy window has not
expired (`cycles < fm_cycles_busy`), else the plain status. The status byte itself has bit 0 = timer A
overflow and bit 1 = timer B overflow (sound/ym2612.c:791, 812, cleared by a status write at 860).
Status is returned when `(a == 0) || (config.ym2612 > YM2612_DISCRETE)` and 0x00 otherwise
(sound.c:135-137, 152-153); both shipped frontends default `config.ym2612` to `YM2612_DISCRETE`
(sdl/config.c:25, libretro/libretro.c:987), so only `address & 3 == 0` (0x4000, 0x4004, ...) returns
status and 0x4001-0x4003 return 0x00.

Word reads of the Z80 area duplicate the byte into both halves: `z80_read_word` = `b | (b << 8)`
(mem68k.c:170-174). Word writes pass only the high byte: `z80_write_byte(address, data >> 8)`
(mem68k.c:221-224).

When `zstate != 3`, 0xA00000-0xA0FFFF reads return open bus (the prefetch word at `m68k.pc`,
`m68k_read_bus_8/16`, mem68k.c:46-62) and writes are discarded (`m68k_unused_*_w`, mem68k.c:65-77);
that mapping is installed at reset (genesis.c:303-306).

Other 0xA1xxxx addresses (mem68k.c:ctrl_io_read_byte):
0xA10000-0xA1001F -> I/O chip (with `(address & 0xE0)` non-zero falling back to open bus, 328-335);
0xA12000 -> Mega CD registers (open bus on a plain MD, 357-428); 0xA13000 -> cart time register or open
bus (430-442); 0xA14100 odd, only when `config.bios & 1`, -> boot-ROM bank switch state with the other
bits from prefetch (444-456); 0xA15000 -> SVP (458-474); 0xA11000, 0xA11200, 0xA11300, 0xA14000,
0xA14400 -> open bus (476-483);
everything else -> `m68k_lockup_r_8/16` (485-488), which for a non-`force_dtack` config asserts HALT and
sets `m68k.cycles = m68k.cycle_end`, i.e. the CPU stops until the end of the frame call
(mem68k.c:84-134). Writes mirror this: 0xA14000-0xA14400 are ignored bytes (986-992) but a **word**
write to 0xA14000 with `config.bios & 1` calls `gen_tmss_w(address & 3, data)` (mem68k.c:1314-1324),
which locks or unlocks the VDP block depending on whether "SEGA" has been written
(genesis.c:403-435); with no boot ROM configured the write does nothing and the VDP is never locked.
0xA14000 reads are plain open bus (no TMSS readback).

---

## 8. 68000 memory map details

`gen_init` (genesis.c:64-234) installs the default map, then `md_cart_init` (genesis.c:174) overlays
0x000000-0x7FFFFF:

| 64 KiB blocks | contents | source |
| --- | --- | --- |
| 0x00-0x3F (0x000000-0x3FFFFF) | cartridge ROM, mirrored by `cart.mask` | cart_hw/md_cart.c:277-367 |
| 0x40-0x7F (0x400000-0x7FFFFF) | unused: reads return open bus, writes ignored | md_cart.c:369-380 |
| 0x80-0xBF (0x800000-0xBFFFFF) | illegal: read/write halts the CPU until end of the line budget | genesis.c:80-90, mem68k.c:84-134 |
| 0xA0 (0xA00000-0xA0FFFF) | Z80 bus / YM2612 (`zstate`-dependent, section 7) | genesis.c:303-306, 482-485 |
| 0xA1 (0xA10000-0xA1FFFF) | I/O and control registers (section 7) | genesis.c:136-142 |
| 0xC0, 0xC8, 0xD0, 0xD8 (0xC00000-0xC0FFFF, 0xC80000-0xC8FFFF, 0xD00000-0xD0FFFF, 0xD80000-0xD8FFFF) | VDP ports, mirrored | genesis.c:92-101 |
| every other 0xC0-0xDF block | illegal (lockup) | genesis.c:80-90 |
| 0xE0-0xFF (0xE00000-0xFFFFFF) | 64 KiB work RAM, mirrored twice | genesis.c:103-115 |

The work-RAM blocks have no handlers, so the CPU core addresses them as `base + (address & 0xfffe)`
(m68k/m68kcpu.h:879-881) and 0xE00000-0xFFFFFF all alias the same 64 KiB.

For a 2 MiB cartridge: `size` is rounded up to a power of two (0x200000), `cart.mask = 0x1FFFFF`
(md_cart.c:321-350), and each ROM block base is `cart.rom + ((i << 16) & cart.mask)` (md_cart.c:358-366).
Therefore 0x000000-0x1FFFFF is ROM and **0x200000-0x3FFFFF is a mirror of 0x000000-0x1FFFFF**.
0x400000-0x7FFFFF reads return the prefetched instruction word (`m68k_read_bus_8/16`, md_cart.c:369-380 +
mem68k.c:46-62) and writes are ignored; 0x800000-0x9FFFFF is the illegal area, so a read there halts the
CPU (`m68k_lockup_r_*`, mem68k.c:108-134) after returning open bus data.

Work RAM at power-on: `gen_reset(hard_reset)` does `memset(work_ram, 0x00, sizeof(work_ram))` (and the
same for Z80 RAM) when `reset_do_not_clear_buffers` is not set (genesis.c:256-261); the comment notes
real hardware is random. So a power-on reset in GPGX leaves work RAM **0x00**-filled.

Also at hard reset (NTSC, no boot ROM): `zstate = 0`, the 0xA0 block is closed, VDP access is *not*
locked (TMSS is only armed when `config.bios & 1`), and the 68000 is started with
`m68k.cycles = ((lines_per_frame - 192 + 159 - (27 * vdp_pal)) * 3420) + 1004` = **784184** for NTSC,
rounded down to a multiple of 7 (genesis.c:250-273). The frame helper treats `m68k.cycles == 0` as
`v_counter == bitmap.viewport.h`, which is 192 at reset (vdp_ctrl.c:330), and 784184 mcycles is 229
lines plus 1004 mcycles, so the first frame position is line 192 + 229 = 421, i.e. 421 - 262 = 159 =
0x9F — the V value of 0x9F that the comment at genesis.c:241-253 records for the first HV read.

---

## 9. 68000 timing extras

Instruction loop (`m68k_run`, m68k/m68kcpu.c:257-319):

```
if (m68k.cycles >= cycles) return;                  // 260-263: nothing to do
m68ki_check_interrupts();                           // 266
if (CPU_STOPPED) { m68k.cycles = cycles; return; }  // 269-273 (HALT/STOP: jump to target)
m68k.cycle_end = cycles;                            // 276
while (m68k.cycles < cycles) {                      // 285
    REG_IR = m68ki_read_imm_16();                   // 300: fetch/decode
    if (m68k.cycles >= m68k.refresh_cycles) {       // 302-307: bus refresh
        m68k.refresh_cycles = m68k.cycles + (128*7);
        m68k.cycles += (2*7);
    }
    execute REG_IR;                                 // 310
    USE_CYCLES(CYC_INSTRUCTION[REG_IR]);            // 311: per-opcode cost
}
m68k.cycle_end = 0;                                 // 318
```

"Bus refresh" delay: a 14-mcycle (2*7) penalty is applied **at most once per instruction**, after the
next opcode has been fetched and before it executes, when `m68k.cycles >= m68k.refresh_cycles`; the
threshold is then pushed 896 mcycles (128*7) ahead (m68kcpu.c:302-307). It is primed at reset to
`((m68k.cycles / (128*7)) * (128*7)) + 128*7` (m68kcpu.c:396-397) and rebased once per frame together
with `m68k.cycles` (system.c:693). Because the check happens once per instruction, a long instruction
can push the actual charge past its nominal point; there is no finer-grained bus arbitration in the core.

Per-instruction cost: `CYC_INSTRUCTION[REG_IR]` in mcycles (m68kcpu.c:311; `USE_CYCLES` adds it
unscaled, m68kcpu.h:519-523). Cycle counts inside instructions (`CYC_MOVEM_W`, `CYC_SHIFT`, Bcc taken,
...) are added by the opcode handlers themselves from the same m68ki_cycles tables
(m68kcpu.h:220-228).

Interrupt cost: `m68ki_cycle_interrupts[(m68k.cycles / 7) % 10]` mcycles, table
`{50,59,58,57,56,55,54,53,52,51} * 7` = **350, 413, 406, 399, 392, 385, 378, 371, 364, 357**
(m68kcpu.h:1387, 1431). It depends on the 68000's phase within the 10-cycle E-clock pattern
(`(cycles/7)%10`), i.e. interrupts are not a constant cost.

Other additions outside the opcode table:

* Exception entry costs (address error uses `CYC_EXCEPTION[EXCEPTION_ADDRESS_ERROR]` minus the
  instruction cost, m68kcpu.h:1380-1383; reset costs `CYC_EXCEPTION[EXCEPTION_RESET]`,
  m68kcpu.c:394).
* `m68k_set_irq_delay` charges the current instruction's cost and executes one extra instruction
  (m68kcpu.c:232-243).
* Every 68000 access to the Z80 bus area adds 7 mcycles (mem68k.c:143-144, 178-179).
* VDP data-port writes during active display can move `m68k.cycles` forward when the write FIFO is full
  (`m68k.cycles = ((fifo_cycles[fifo_idx] + 6) / 7) * 7`, vdp_ctrl.c:2497-2498).
* 68000-bus DMA sets `m68k.cycles = dma_endCycles` outright (vdp_ctrl.c:746-750).
* `HALT`/`STOP` make `m68k_run` snap `m68k.cycles` to the end of the current run (m68kcpu.c:269-273;
  `m68k_pulse_halt` sets `STOP_LEVEL_HALT`, m68kcpu.c:400-404), and illegal-area accesses do the same
  via `m68k.cycles = m68k.cycle_end` (mem68k.c:84-134).

---

## 10. Line colour redraw on a VDP write during active display

Scope: Mode 5 on the 68000 side, NTSC, active lines 0..223. Status tags: **SEEN** means observed in
this run's reference event log for frames 25671..25678 of `play_round2_1` (clocks, line numbers,
colour-memory addresses and counts only); **READ ONLY** means read in the reference source and not
exercised by those logs. Source pointers are `core/vdp_ctrl.c`, `core/vdp_render.c` and
`core/system.c`; the FIFO timing itself is section 2.3-2.5 of `docs/hw/platform_spec.md`.

1. **Trigger: CRAM data-port write that changes the stored word.** A data-port write whose
   destination code is CRAM enters the colour-redraw path only if the packed 9-bit value differs
   from the word already stored at that colour-memory address; a write of the same packed value
   does nothing. When the other conditions below hold, it calls `remap_line`, which rewrites the
   current line's pixels from the colour table. [SEEN: all 32 redraw events in the 8 frames have
   the CRAM-write cause; equal-value CRAM writes in the same frames produce no redraw event.
   READ ONLY: `vdp_bus_w` CRAM branch, core/vdp_ctrl.c:2291-2327, stored-word comparison at 2300,
   redraw call at 2325.]

2. **Trigger and non-trigger register writes; VRAM writes.** A VDP register 7 (backdrop colour
   index) write whose border index changes also calls `remap_line` (colour lookup only). VSRAM
   data-port writes never call `remap_line`: when register 11 bit 2 (2-cell vertical scroll)
   is set, the line is active, display is enabled and the clock is in the same window, the VSRAM
   branch calls a full `render_line` from current state instead. Other register writes have their
   own full-`render_line` paths for registers 0, 2/3/4 and width changes; register 5 reparses
   sprites without redrawing the line. VRAM data writes do not call `remap_line`. [SEEN: no VRAM
   write produces a redraw event; all observed redraw events are CRAM writes. READ ONLY:
   `vdp_reg_w` case 7 at core/vdp_ctrl.c:1996-2026; VSRAM branch at 2340-2353; other register
   paths in `vdp_reg_w`.]

3. **Clock window: line start through +860 inclusive, +861 exclusive.** The test is the active
   line and `m68k.cycles <= mcycles_vdp + 860`; the comparison is inclusive, so a write at line
   offset 860 still redraws and one at 861 does not. `mcycles_vdp` is the nominal line start
   `F(L) = ((L + 38) mod 262) * 3420` mclk. For line 213 the nominal start is 858420 mclk, so the
   window is 858420..859280 mclk inclusive. [READ ONLY: core/vdp_ctrl.c:2322 and 2021. SEEN:
   observed line-213 redraws at 858508, 858774 and 859243 all lie in that window, and CRAM writes
   later on line 213 above 859280 produce no redraw.] The logged `R` render clock can be later
   than the nominal line start because a 68000 instruction from the previous line's run can
   overrun the line boundary before the line is drawn: frame 25672 logs line 213 at 858508, which
   is nominal start + 88; the window is still measured from the nominal start, not from that
   logged render clock. [SEEN for the +88 instance; READ ONLY for the overrun mechanism
   (`system_frame_gen` line loop, core/system.c:637-667).]

4. **FIFO advanced clock.** A port write logged at its raw 68000 clock can be evaluated at a later
   68000 clock after the VDP data-port handler applies a full-FIFO hold.
   `docs/hw/platform_spec.md` sections 2.3-2.5 already give the completion slots and the hold:
   when the FIFO is full, the CPU counter is advanced to the smallest multiple of 7 at or after
   the oldest pending completion. The redraw comparison uses that post-hold `m68k.cycles`, not
   the raw port-write clock, and the hold also delays the instructions after the write. [SEEN:
   frame 25672 on line 213 logs two CRAM port writes at raw clock 858508; the first redraw is
   logged at 858508, the second at 858774 (line offset 354), after the FIFO hold. READ ONLY:
   core/vdp_ctrl.c:2478-2534, hold at 2497-2498; `docs/hw/platform_spec.md` 2.3-2.5.]

5. **Per-pixel state remembered; colour lookup only.** `remap_line` does not rerun
   `render_line`, background/sprite rendering, sprite parsing or scroll/priority selection. It
   walks the line buffer of pixels already chosen for the line and looks up each pixel's colour
   table entry in the current palette table. The line-buffer byte keeps the pixel's colour-index
   state, including the palette line and priority/shadow/highlight selection, not an RGB value;
   backdrop pixels use palette entry 0, whose colour is supplied from the border colour-memory
   entry. Consequently only pixels whose chosen entry changes colour change on screen; a changed
   CRAM entry used by 0 pixels of the row changes 0 pixels. A platform implementation must keep
   this per-pixel index/palette/priority state (or equivalent) from the first draw and redo only
   the colour lookup; keeping only output RGB cannot reproduce a backdrop change or a later
   palette write correctly. [READ ONLY: core/vdp_render.c `remap_line`, 4929-4988, and the
   line-buffer writers. SEEN: in frame 25672 line 213, the write to colour-memory address 0x001E
   changed 10 pixels (columns 34-38 and 98-102), while the write to address 0x001C changed 0;
   in frames 25673, 25674, 25675 and 25677 rows stayed unchanged where the rewritten entries had
   usage count 0.]

6. **Line number: the line just drawn.** The CRAM branch and register-7 branch pass `v_counter`
   to `remap_line`: the line currently being executed by the 68000. `system_frame_gen` renders
   line N before running the 68000 for line N, so a qualifying write later on that line rewrites
   row N (the row just drawn), with the same line number as that frame's first draw. It is not
   line N+1 and not a future row. The active-line condition is `v_counter < bitmap.viewport.h`,
   which is lines 0..223 in this 224-line NTSC mode. [READ ONLY: core/vdp_ctrl.c:2322, 2021;
   core/system.c:637-667. SEEN: each observed redraw event on line 213 follows the same frame's
   line-213 draw; rows 212, 214 and 215 keep 0 differing pixels across all 8 frames.]

7. **Several writes on one line.** There is no coalescing: each qualifying write calls
   `remap_line` separately, and each call uses the palette state as updated by the writes so far.
   Two writes inside the window both redraw; a later write beyond the window still updates the
   CRAM/palette for later lines but does not redraw the current row, and a write of the unchanged
   packed value does not enter the path. [SEEN: lines 213 in frames 25672, 25675, 25676, 25677
   and 25678 each have two redraw events at different clocks; frame 25672 and 25676 change 10
   pixels while 25675 and 25677 change 0 where the rewritten entries are unused; later CRAM
   writes on the line beyond +860 produce no redraw. READ ONLY: core/vdp_ctrl.c:2291-2327.]

8. **Backdrop register and display-disabled condition (READ ONLY).** On the CRAM path the
   redraw additionally requires `(reg[1] & 0x40) || (written index == current border index)`,
   i.e. display enabled or the write targets the border/backdrop colour-memory entry; it does not
   test register 11 bit 2. On the register-7 path the same active-line and +860 window condition
   applies, with no display-enable test, and the call is made only when the border index changes.
   In the observed frames display was enabled on every rendered line (`display_enable=1` in all
   1,792 `R` lines) and no register-7 write occurred on lines 200..223, so neither the
   display-disabled CRAM branch nor the register-7 redraw was exercised; both statements are READ
   ONLY from core/vdp_ctrl.c:2322 and 2021-2025. [READ ONLY; SEEN only the absence of such events.]

9. **Worked example (no colour values).** Take frame 25672, line 213. Its nominal start is
   858420 and its window ends at 859280 inclusive. Two CRAM data-port writes on line 213 are in
   the window: one at 858508 to colour-memory address 0x001C (entry 14, used by 0 pixels of row
   213) and one at 858774 to address 0x001E (entry 15, used by 10 pixels). Both address entries
   change, so the reference redraws line 213 at their clocks; at frame end row 213 differs from
   its first-drawn copy in exactly 10 pixels, columns 34-38 and 98-102, and no other row
   differs. In frame 25673 a port write to address 0x001C is logged at raw clock 858522; its FIFO
   hold advances the 68000 clock to 858774, where the redraw is logged (still inside the
   window), and the entry is used by 0 pixels of row 213, so row 213 ends unchanged. [SEEN:
   reference event log for 25671..25678 and the row-difference and pixel-usage counts of that
   run; no pixel values are listed here.]

10. **Not established.** The display-disabled CRAM branch and the register-7 backdrop redraw are
    READ ONLY; the active-line VSRAM full-`render_line` path (register 11 bit 2 set) was not
    exercised because all VSRAM writes in these frames are on blanking line 239; the full
    `render_line` paths for register 0, register 2/3/4 and width writes were not exercised; no
    register write on lines 200..223 other than the observed CRAM writes occurred; the scene
    state that selects the 10 pixels using entry 15 in some frames and 0 in others was not
    investigated; and whether a changed CRAM entry that maps to the same output colour hides a
    pixel change was not observed. No claims are made here for lines outside 200..223, other
    modes, PAL, 240-line height or other register combinations. [READ ONLY unless a SEEN pointer
    is given above.]

### 10.1 Extensions and corrections from the behaviour review

- The stored-colour comparison uses only the nine colour bits of the 16-bit data word: bits
  1-3 red, 5-7 green, 9-11 blue; bits 0, 4, 8 and 12-15 do not take part. This is the packing in
  `vdp_bus_w`, core/vdp_ctrl.c:2296-2300. [SEEN: the ignored-bit and changed-bit cases in the
  corrected test; READ ONLY: the exact source packing.]
- If a full-FIFO hold advances the 68000 clock past the end of the line in which the write was
  issued, the redraw test is still against that line's start and the current line number is
  still that line, so the clock is past +860 and no row is recoloured; the next line is drawn
  normally later. [READ ONLY: core/vdp_ctrl.c:2478-2534 and 2313-2326. No chronological public
  write sequence in this run produced such a crossing.]
- Register 7 uses bits 0-5 as the border index and bits 6-7 do not participate; a write that
  changes only bits 6-7 recolours nothing. The register path has no display-enable test and no
  FIFO hold (control-port writes are not data-port FIFO entries); the clock is the 68000 clock
  at the write, compared with the same active-line and +860 window. [SEEN: reg7 bit, display-off
  and +860 cases; READ ONLY: core/vdp_ctrl.c:1996-2026.]
- The drawn line buffer keeps 0x40 for a normal backdrop pixel, and left-column blanking and a
  display-disabled line both fill the visible line with that backdrop value; therefore those
  pixels are backdrop at normal brightness for a later recolour. The line buffer also keeps the
  brightness selection for non-backdrop pixels. [SEEN: left-blank and display-off row cases;
  READ ONLY: core/vdp_render.c:4880-4916 and 4929-4988.]
- A write after the nominal start of line N+1 but before row N+1 is drawn is made with the
  current line still N: it recolours no row, and row N+1 is later drawn with the new colour.
  [READ ONLY: core/system.c:622-682; no straddling case.]
- A 68000-to-colour-memory DMA word goes through the same bus-write path and recolours once for
  each word that changes the stored colour; a fill whose destination is colour memory updates
  the colour memory directly without calling the row recolour. [SEEN: the DMA-word case; READ
  ONLY: core/vdp_ctrl.c:3091-3150 and 3279-3319 for the fill.]
- The rule covers active lines 0..223; a write on line 224 or in vertical blank has
  `v_counter` outside that range and recolours nothing. [SEEN: line 0, line 223 and line 224
  cases; READ ONLY: core/vdp_ctrl.c:2322 and 2021.]
- A display-width change on active line 3..223 is applied on the next frame, so a later
  recolour on that line in the same frame uses the width the row was drawn with. A width change
  on lines 0..2 redraws rows 0..current with the new width, and a change in blanking takes effect
  on the next frame; the recolour then uses the width the row currently has. [READ ONLY:
  core/vdp_ctrl.c:2172-2195; no separate width-change case.]
- Mode 4 is outside this rule. [READ ONLY: the CRAM branch's active condition is in the Mode 5
  data-port path; no Mode 4 claim is made here.]

### 10.2 Line-redraw answers from the reference source

- **240-line height.** The active-line range follows the viewport height selected from register
  1 bit 3: Mode 5 is 240 active lines when it is set and 224 when it is clear. The frame loop
  renders lines 0..height-1, and both recolour branches test the current line against that
  height, so in a 240-line display a qualifying write on lines 0..239 recolours that line's
  framebuffer row. [READ ONLY: core/system.c:410-425, 625-682; core/vdp_ctrl.c:2021, 2322;
  core/vdp_render.c:4929-4938. No movie and no test sets the 240-line height.]
- **Reset drawn-row state.** The reference has no separate drawn-row record. Reset clears the
  line buffer and framebuffer in `render_reset` (unless `reset_do_not_clear_buffers` is set),
  and `vdp_reset` sets the viewport height to 192 and leaves `v_counter` at the viewport height,
  outside active lines. Normal frame order renders a line before the 68000 runs for that line,
  so no active-line write precedes a row draw. If an active `v_counter` is paired with an
  unrendered row, `remap_line` remaps the cleared line buffer into that row. [READ ONLY:
  core/vdp_render.c:4836-4851; core/vdp_ctrl.c:328-332; core/system.c:345-353, 625-641.]
- **Saved state.** `vdp_context_save` stores SAT, VRAM, CRAM, VSRAM, registers, address and
  code state, status, FIFO, counters and DMA state, not the line buffer or per-pixel redraw
  metadata. `state_load` resets the system first, clearing the line buffer through
  `render_reset` when fast savestates are off, and then loads VDP state without restoring the
  line buffer. A restored state has no drawn row until a line is rendered. [READ ONLY:
  core/vdp_ctrl.c:480-505; core/state.c:63-66, 118; core/vdp_render.c:4836-4851.]
- **Lifetime of the remembered row.** One active pixel row buffer exists (`linebuf[0]`);
  `render_line` overwrites it on every row draw and nothing clears it at a frame boundary.
  Writes during vertical blanking fail the active-line test, and the next active-line draw
  overwrites the buffer. `remap_line` always reads that buffer and writes to the framebuffer row
  of its line argument, and neither recolour branch checks that the most recently drawn row's
  line equals the line argument (`v_counter`). Thus a qualifying write on active line L
  recolours row L from the most recently drawn row's pixels even when row L was not the row
  drawn last; in normal frame order the two lines coincide. [READ ONLY:
  core/vdp_render.c:584, 4862-4926, 4929-4938; core/vdp_ctrl.c:2021-2024, 2322-2325;
  core/system.c:625-641. No case draws a different active row before a write.]
- **Stored value compared.** The CRAM branch packs the 16-bit bus word into nine bits and
  compares that packed value with the nine-bit word stored at the CRAM address before writing;
  bits 0, 4, 8 and 12-15 are dropped by the packing and the stored word is the packed value, so
  only the nine colour bits take part on either side. [SEEN: `ignored_colour_bits` versus
  `changed_colour_bit`; READ ONLY: core/vdp_ctrl.c:2294-2300, 2306.]
- **Order of store and recolour.** The CRAM branch writes the packed colour to CRAM and updates
  the palette entry (and the backdrop entry when the index is the border) before the
  active-line/window check calls `remap_line`. The register-7 branch stores the register,
  updates the border index and updates the backdrop palette entry before calling `remap_line`.
  The row lookup therefore sees the new colour and the row shows it. [SEEN: `inside_used` and
  `inside_border`; READ ONLY: core/vdp_ctrl.c:1998-2024, 2296-2325.]
