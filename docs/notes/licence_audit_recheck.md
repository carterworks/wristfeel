# Licence audit, second pass (independent check of the rewrite)

Scope: the functions that `docs/notes/licence_audit.md` put on its rewrite list, as they
stand in the working tree after the rewrite:

- `src/platform/vdp_io.c`: `vdp_dma_update`, `vdp_read_status`, `fifo_schedule_write`,
  `fifo_completion`, `hcounter_h40`, `vdp_read_hv`, plus every static helper and table in that
  file the first audit does not list;
- `src/platform/io.c`: `io_reset`, `pad_read`, plus new helpers;
- `src/platform/sched.c`: `hint_tick`;
- `tests/platform/test_vdp_io.c` and `tests/platform/test_sched.c` (reference source only; measured
  numbers are allowed).

Reference: Genesis Plus GX (`$GPGX_SRC/core`, libretro rev `099c962e`).  The rewrite was made
from `docs/hw/platform_spec.md`; this note checks the result against the reference, not against
the spec's own wording.

## Method and classes

Every listed function was read side by side with its reference counterpart, together with the
statics it calls.  Compared: statement order, decomposition into helpers, variable roles, data
representation, tables (name, length, encoding, values), distinctive tricks and sentinels, and
comments.  Nothing was built or run; this is a structural reading.

The classes are the first audit's, sharpened by one question: **is any element of the body
explained only by the reference, rather than by the hardware or by the behaviour spec?**

- **OWN** - no such element.  Whatever the two bodies share is a hardware fact (a number, a bit,
  a register rule) or a rule the spec states in the same words, and the decomposition,
  representation and order are the project's.
- **SIMILAR** - one or more reference-specific elements remain (a sentinel, a table encoding, a
  nesting or comparison order the hardware does not dictate), but the body is not a
  statement-for-statement copy.
- **TRANSCRIBED** - the body follows one reference function statement by statement: the same
  sub-expressions, in the same order, with the same magic values.

"Reference-specific" is not the same as "wrong": a SIMILAR body can be correct and still carry a
detail that only the reference's source explains.

## 1. `src/platform/vdp_io.c`

### `vdp_dma_update` (`vdp_io.c:372`)

- First audit: **TRANSCRIBED**.  Now: **TRANSCRIBED**.
- Reference: the DMA update function in `core/vdp_ctrl.c` (the body at 665-800).
- The ten-step numeric pipeline corresponds one for one and in the same order: rate from a
  2x2 display/mode choice; halve the rate with a shift by the transfer type's low bit; for the
  one-slot 68K-bus type substitute 161 for 166 and 198 for 204 after the halving; for a fill add
  two line-times divided by the rate to the start time; blanking budget
  `(262 - H - 1) * 3420 - t` else `line_start + 3420 - t`; `units = budget * rate / 3420`; clamp
  with the comparison inverted but the same two assignments (`units = length`,
  `budget = units * 3420 / rate`); `end = start + budget`; freeze the CPU for the two 68K-bus
  types or set status bit 1; transfer; zero the length registers and rewrite the source.
- The differences are exactly the ones the first audit already recorded as not breaking the
  correspondence: a `dma_rate` helper with ternaries instead of the `dma_timing[2][2]` table,
  64-bit counters, a separate finish helper, an explicit `budget <= 0` branch instead of the
  reference's unsigned wrap, and the length decrement moved after the transfer.
- One detail is reference-specific rather than hardware: `rate >>= (dma_type & 1);` relies on the
  same internal type numbering (0/1 = 68K-bus to CRAM-VSRAM/VRAM, 2 = fill, 3 = copy) and the same
  bit trick to select the two-slot forms.  The numbering is spec 4.1; the shift is the reference's
  way of using it.  Together with the unchanged statement chain this keeps the function in the
  transcribed class.

### `vdp_read_status` (`vdp_io.c:161`)

- First audit: **TRANSCRIBED**.  Now: **OWN**.
- Reference: the 68K control-port read in `core/vdp_ctrl.c` (1266-1341).
- The effects are the same set (busy clear, sprite latches returned and cleared, FIFO bits,
  VBLANK force, HBLANK window) because spec 3.2/3.3 lists them, but the body is re-ordered: ours
  computes HBLANK first, then the display-off VBLANK, then the two FIFO bits, and clears the
  sprite latches and the command latch last; the reference computes the FIFO bits first and
  HBLANK last.
- The reference copies the whole status into the return value and masks it only where it clears;
  ours masks to ten bits at capture and at return.
- The busy clear is a single conjunction of the spec's three conditions here; the reference nests
  the length and time tests.  The VINT bit is not computed in this function at all (it comes from
  the scheduler's latch), and the reference's instruction-cost adjustment is absent (spec 0 fixes
  that difference).
- No sentinel, table, mask constant or comment of the reference remains.  The masks used
  (`0x02`, `0x04`, `0x08`, `0x100`, `0x200`, `0x60`) are the register's bit meanings.

### `fifo_schedule_write` (`vdp_io.c:139`)

- First audit: **TRANSCRIBED**.  Now: **SIMILAR**.
- Reference: the FIFO scheduling block of `vdp_68k_data_w_m5` in `core/vdp_ctrl.c` (2478-2530).
- What changed materially: the slot search moved into `fifo_completion`, with an explicit
  next-line wrap instead of the reference's continuation entries; the byte width is derived at the
  call from the code register instead of a `fifo_byte_access` flag set elsewhere; the CPU hold is
  guarded by a `hold > g_cpu.cycles` comparison; `oldest`, `newest` and `start` are immutable
  locals instead of reusing the reference's mutable cycle variable.
- What still corresponds: the nested test "before the newest entry, and also before the oldest ->
  hold the CPU to the next multiple of 7, then resume from the newest", and the rounding written
  as `(O + 7 - 1) / 7 * 7`.  Both are stated in spec 2.3 step 2 and 2.5 ("the smallest multiple of
  7 at or after O"), so they are explained by the behaviour spec.
- Judgement: no reference-only fact is needed to explain the body, but the nesting and the
  rounding expression are the closest remaining shape to the reference's block of the whole file.
  It is on the list below as a two-line, optional change.

### `fifo_completion` (`vdp_io.c:113`)

- First audit: **SIMILAR**.  Now: **SIMILAR**, acceptable.
- Reference: the slot arithmetic at the end of the same reference block.
- Ours: locate the line start from the absolute time, scan the in-line offset table for the first
  entry strictly after the offset, move to the next line (first slot) when the scan runs out, add
  one slot for a two-slot (VRAM word) destination and wrap again, return `line_start + offset`.
- The reference subtracts the line start from the cycle count, advances an index while the offset
  is at or past the table entry, indexes the table with the byte-access flag, and stores a table
  value that already includes the line time in its continuation entries.
- Shared: "first slot strictly after the offset; a VRAM word takes one more slot" - spec 2.3
  steps 3-4.  Different: data representation (in-line offsets vs offsets with a line time added),
  wrap handling, and the width as an argument.

### `hcounter_h40` (`vdp_io.c:45`) and `hsync_runs` (`vdp_io.c:47`)

- First audit: table `run[19]` classified SIMILAR (as part of `hcounter_h40`).  Now: **OWN**.
- Reference: `core/hvc.h:cycle2hc40[3420]`, one H value per master clock.
- Ours: piecewise arithmetic for the 16-clock region, the two one-count regions, a summation loop
  over 19 run lengths (uint8) for 0xE5..0xF7, and the 16-clock region again from 652.
- The numbers 16, 17, 20, 20, 20, 18, ... are the measured H-counter run lengths of the console;
  spec 7.3 lists them with their first offsets, and section 8.3 gives the black-box measurement
  (read the HV counter at every master clock of a line and run-length encode it).  Anyone with a
  cartridge and a calibrated loop obtains the same numbers.
- Representation differs completely: a 3420-entry byte table vs 19 run lengths plus formulas;
  the table is also longer and holds final values, not durations.  Only the facts are shared.

### `vdp_read_hv` (`vdp_io.c:76`), latch in `vdp_reg_write` (`vdp_io.c:238`) and reset value (`vdp_io.c:550`)

- First audit: **SIMILAR**, "same 17-bit latch sentinel (`0x10000`)".  Now: **SIMILAR**, with the
  same reference-specific detail still present.
- Reference: `core/vdp_ctrl.c:vdp_hvc_r` (1453-1500) and the register-0 and register-1 latch
  sites (1653-1666, 1854-1860, 1901).
- The decomposition is the same: a 32-bit latch word whose bit 16 means "armed"; if armed and
  Mode 5, return the low 16 bits; if armed in Mode 4, keep only the low byte as H; otherwise
  compute H from the line offset.  V then comes from the V counter in both.
- The latch is written as `vdp_read_hv() | 0x10000` at exactly the two sites the reference uses
  (register 0 bit 1 set, and Mode 5 entry while register 0 bit 1 is set), and reset to `0x10000`
  (the reference resets it to `0x10000` as well).  A separate "valid" flag, or a two-field H/V
  latch, is the obvious independent representation; the 17th bit is not a hardware fact.
- Genuinely different: H comes from our arithmetic table (`hcounter_h32`/`hcounter_h40`) rather
  than a 3420-entry lookup; V comes from `hw_scanline()` and the 0xEA wrap; the reference's
  interlace and next-line handling is absent; Mode 4 freezing only H is implemented per spec 7.4;
  the latch is only honoured in Mode 5 and only cleared/re-taken on a Mode 5 entry, whereas the
  reference also latches when Mode 4 is entered.

### New statics and tables the first audit does not list

| item | where | assessment |
|---|---|---|
| `vcounter()` | `vdp_io.c:66` | New helper.  Line number modulo 262, values above 0xEA reported as `line - 262` in the low byte.  Spec 7.1 states both rules; the 0xEA limit is the NTSC 224-line V-counter maximum (the reference's `vc_table[1][0]`).  No reference structure: the reference converts inside its HV read and adds an interlace/next-line test.  **OWN**. |
| `slot_offsets_h32[16]`, `slot_offsets_h40[18]` | `vdp_io.c:102`, `:107` | Renamed and shortened from the first audit's `fifo_timing_h32[16]`/`fifo_timing_h40[18]`.  Values unchanged: the VDP byte-access slot offsets.  Hardware facts, measured by writing one word/CRAM entry from an empty FIFO at every line offset and polling status bit 9 (spec 8.3).  Representation now differs from the reference: 16/18 in-line offsets, no continuation entries, so the length is 16/18 against the reference's 28/30, and the name is ours.  **OWN**. |
| `hsync_runs[19]` | `vdp_io.c:47` | See `hcounter_h40` above: 19 uint8 durations, our encoding of measured values.  **OWN**. |
| `HBLANK_H32_START/END`, `HBLANK_H40_START/END`, `VCOUNT_MAX_NTSC_224` | `vdp_io.c:8-13` | The HBLANK windows and the V-counter limit.  Spec 3.1 and 7.1 list them; measured by scanning the status bit 2 over a line and reading the HV counter (spec 8.3).  The reference keeps them in mutable per-register members set when a register changes; ours are constants of the two modes.  **OWN**. |

## 2. `src/platform/io.c`

### `io_reset` (`io.c:38`)

- First audit: **SIMILAR** (recommended for rewrite).  Now: **OWN**.
- Reference: `core/io_ctrl.c:io_reset` (291-335), sixteen individual assignments under a
  Mega-Drive/Game-Gear branch, with the CD-presence bit or-ed in afterwards.
- Ours: one `memset`, then the four registers that are not zero, written through named enum
  indices; then the project's own state (pad snapshots, Z80 state, 8 KiB Z80 RAM).  No
  `reset_value[16]` table remains, no per-model branch, and no CD-detection code.
- The values are register reset facts (spec 6.2 table; measured by reading all sixteen registers
  immediately after reset, spec 8.3).  0xA0 decodes as overseas/NTSC/no CD/no boot ROM.
- Shared: the values only.  The statement form is different and shorter.

### `pad_read` (`io.c:57`)

- First audit: **SIMILAR** (recommended for rewrite).  Now: **OWN**.
- Reference: `core/input_hw/gamepad.c:gamepad_read` (100-181), a `State` byte or-ed with 0x3F, a
  TH-transition counter with latency, a `step` value selecting eight cases for the 6-button
  protocol, and packed masks such as the two D-pad and face-button nibbles combined in one
  expression.
- Ours: the TH level from the control and data registers, then two branches that start from the
  idle byte (0x7F with TH high, 0x33 with TH low) and clear one bit per pressed button, then the
  control-mask combination.  No counter, no latency, no state byte, no 6-button mode.
- The bit positions and active-low sense are the published pad truth table (spec 6.3): TH high
  gives C, B, Right, Left, Down, Up on D5..D0 with D6 = 1; TH low gives Start, A on D5/D4, D3/D2
  forced 0, Down, Up.  The per-button masks are hardware facts.
- The tail - `mask = 0x80 | control`, data bits where the mask is set, pad bits elsewhere - is
  the same expression the reference uses in its I/O-chip register read (`io_ctrl.c:io_68k_read`,
  451-485), not in `gamepad_read`; the first audit compared this function only with the pad
  protocol.  Spec 6.3 states the rule in exactly that form ("`mask = 0x80 | control`; bits set in
  `mask` return the written data register's bits"), so the shared expression is the spec's.  Two
  lines; worth knowing, not a reason to rewrite.

### New items in `io.c`

No new static functions.  New declarations only: the `enum` of register indices (`io.c:14-32`)
and `IO_VERSION_USA_NTSC` (`io.c:12`).  Names and values are the register map of spec 6.2; the
enum removes the reference's numeric indices from `io_reset`.  Nothing to classify beyond that.

## 3. `src/platform/sched.c`

### `hint_tick` (`sched.c:84`)

- First audit: **SIMILAR**, "the whole content is the hardware down-counter rule".  Now:
  **SIMILAR**, with one small reference-specific detail left.
- Reference: the H-counter step in the active-line part of `core/system.c:system_frame_gen`
  (647-664), against the reload at line 261 (586) and the frame-start tick (475-481).
- The rule is spec 5.1: at zero, reload from register 10 and set the pending flag; otherwise
  decrement.  There is no second way to express it, and the reload-then-flag order is the spec's.
- Ours replaces the reference's inline level-4 request with a return value that tells the
  scheduler to recompute the level, which is this project's IRQ model.  That part is ours.
- Remaining detail: `vdp.hint_pending = 0x10`.  The value is the reference's convention - its
  pending byte holds the interrupt-enable bit (0x10 = register 0 bit 4, 0x20 = register 1 bit 5),
  and it tests the pending flag by and-ing it with the enable register.  Our code stores the same
  two values (`0x20` in `vint_point`, `sched.c:133`) but only ever tests them as booleans, so a
  plain 1 would do.  It is listed below as a minor item.

## 4. Tests

`tests/platform/test_vdp_io.c` and `tests/platform/test_sched.c` contain no reference source.
What they contain is: the measured vectors of `docs/hw/platform_spec.md` sections 2.7, 3.4, 4.8,
5.2, 6.2-6.6, 7.5 (completion times, HBLANK edges, freeze times, per-line rates, HINT line lists,
reset bytes); the hardware constants 3420, 262, 224, 131376 and the state-file sizes; and the
project's own interfaces.  Two things to note:

- `test_sched.c:494` has a comment that mentions the reference by name ("the first HV counter
  value the reference reports is 0x9F").  It records a measurement, not code; harmless, but it is
  the only place in the tests that refers to the reference.
- `test_vdp_io.c:367-387` (`test_irq`) writes the internal pending sentinels `0x20` and `0x10`
  directly and asserts they survive a VINT acknowledgement.  That pins the reference-flavoured
  representation described under `hint_tick`; if the sentinel is changed, this test changes with
  it.

Nothing in either file is derived from the reference's expression.

## 5. Summary

| function | first audit | now | residual reference-specific detail |
|---|---|---|---|
| `vdp_dma_update` | TRANSCRIBED | **TRANSCRIBED** | the whole arithmetic chain, incl. `rate >>= (dma_type & 1)` and the 161/198 substitution after halving |
| `vdp_read_status` | TRANSCRIBED | **OWN** | none |
| `fifo_schedule_write` | TRANSCRIBED | **SIMILAR** | nested newest/oldest test, `(O + 7 - 1) / 7 * 7` (both spec 2.3/2.5) |
| `fifo_completion` | SIMILAR | **SIMILAR** (acceptable) | none: in-line offsets + explicit wrap vs continuation entries |
| `hcounter_h40` / `hsync_runs` | SIMILAR | **OWN** | none: 19 run lengths vs a 3420-entry table |
| `vdp_read_hv` (+ latch writes) | SIMILAR | **SIMILAR** | 17-bit `0x10000` latch sentinel at three sites |
| `vcounter` | not listed | **OWN** | none |
| `slot_offsets_h32/h40` | "copied table" | **OWN** | none: renamed, in-line only, 16/18 entries |
| `HBLANK_*`, `VCOUNT_MAX_NTSC_224` | not listed | **OWN** | none |
| `io_reset` | SIMILAR (required) | **OWN** | none |
| `pad_read` | SIMILAR (recommended) | **OWN** | none |
| `io.c` register enum / version constant | not listed | **OWN** | none |
| `hint_tick` | SIMILAR (required) | **SIMILAR** | `hint_pending = 0x10` (and `vint_pending = 0x20`) |

Against the first audit's nine-item rewrite list: the three transcribed functions are now
`vdp_read_status` (OWN), `fifo_schedule_write` (SIMILAR) and `vdp_dma_update` (still
TRANSCRIBED); the copied table is re-encoded as `slot_offsets_*` (OWN); `hcounter_h40` is OWN;
`vdp_read_hv` keeps its sentinel (SIMILAR); `io_reset` and `pad_read` are OWN; `hint_tick` keeps
its two-value pending convention (SIMILAR).

## Still to rewrite

1. **`vdp_dma_update` (`vdp_io.c:372`) - required.**  Transcribed, unchanged in substance.  The
   specific detail: the ten-step chain in the reference's order with the reference's
   sub-expressions - the rate table replaced by ternaries but halved with a shift by the type's
   low bit, then 161/198 substituted after the halving; the fill adjustment added to a copy of the
   start time; the clamp written as the same two assignments with the comparison inverted; the
   end time computed as start plus budget; the freeze assignment and the busy bit in the same
   two branches; transfer; then the register block.  To change: express it as the spec's four
   paragraphs (rate per type, budget, clamp, transfer-and-finish), e.g. a per-type rate switch
   that returns the two numbers for that type instead of halving a shared table value, a `min()`
   clamp, and the transfer inside the type branch.
2. **`vdp_read_hv` (`vdp_io.c:76`) with the latch sites (`vdp_io.c:253`, `:261`, `:550`) -
   required.**  The specific detail: `0x10000` used as the "latch armed" bit in the same 32-bit
   word, set with `| 0x10000` at the same two places and initialised to the same value at reset,
   with the reference's armed -> mode test -> low-byte-else-lookup shape.  To change: a separate
   `hvc_latched` flag (or an H byte and a V byte that are only read when the flag is set), and
   `vdp_reg_write`/`vdp_reset` written against it.  The tests only see the returned word, so
   nothing else changes.
3. **`fifo_schedule_write` (`vdp_io.c:139`) - optional.**  The specific detail: the hold test
   nested inside the newest-entry test and the rounding written as `(O + 7 - 1) / 7 * 7`.
   Flattening to `start = now > newest ? now : newest;` plus one combined hold test, and letting
   `fifo_completion` do the rounding, removes the shape at no cost.
4. **`hint_tick` (`sched.c:84`) - optional, small.**  The specific detail: the pending flag is
   set to `0x10`, the reference's pending-byte convention (the enable bit), and `vint_point`
   sets `0x20` likewise.  A plain 1/true reads better and cannot be mistaken for the reference's
   line.  It touches `src/platform/vdp.h` (another task's file) and
   `tests/platform/test_vdp_io.c:367-387`.

Items 1 and 2 are the ones that matter for the licence question.

## The SIMILAR functions of the first audit that were not rewritten

The first audit's tables contain 28 SIMILAR rows.  Three of them were rewritten - `io_reset` and
`pad_read` are now OWN, `hint_tick` is still SIMILAR but rewritten in form - which leaves 25.  (The
brief says 28 not rewritten; by the first audit's own tables the number is 25.  They are all
listed here, so the count can be checked row by row.)

Lines are approximate current source lines including braces.

| # | function | file:line | why leaving it is acceptable |
|---|---|---|---|
| 1 | `io_chip_read8` | `io.c:91` | Offset switch over the sixteen-register map: ports 1-3 through the pad rule, everything else the stored byte.  Ours puts the port work in helpers; the reference reads its port object and combines the control mask inline. |
| 2 | `io_chip_write8` | `io.c:103` | Read-only registers, the S-Ctrl 0xF8 mask, stored registers: register rules from spec 6.2, expressed as a switch on the offset. |
| 3 | `z80_read8` | `io.c:136` | A seven-master-clock (one 68000 cycle) charge, the `(addr >> 13) & 3` decode, 8 KiB mirror: hardware.  The YM2612 area is a two-value stub instead of a handler call. |
| 4 | `z80_write8` | `io.c:150` | Same decode and charge; writes reach only the RAM.  No lockup case, no YM2612 writes. |
| 5 | `io_read8` | `io.c:192` | Page decode from spec 6.1 (0x00 with `(addr & 0xE0) == 0`, 0x11 bus acknowledge, VDP mirrors).  Ours returns 0xFF for open bus; the reference reads prefetched bus data. |
| 6 | `io_read16` | `io.c:214` | Word form of the same decode, byte duplicated in both halves (spec 6.1). |
| 7 | `io_write8` | `io.c:237` | Same decode as an if-chain over the page byte; odd-byte-only rule and low-byte word write from spec 6.1.  No PSG, time or CD writes. |
| 8 | `io_write16` | `io.c:265` | High byte forwarded; same decode.  Nine lines of the same rule as the byte form. |
| 9 | `hcounter_h40` | `vdp_io.c:45` | Now OWN; see above. |
| 10 | `vdp_read_hv` | `vdp_io.c:76` | Not acceptable: item 2 of the list above. |
| 11 | `fifo_completion` | `vdp_io.c:113` | First slot strictly after the offset, one extra slot for a word: spec 2.3.  Explicit wrap, no continuation entries, no shared expression. |
| 12 | `vdp_irq_ack` | `vdp_io.c:198` | VINT first, else clear the line flag; our acknowledgement only updates the pending flags and lets `vdp_irq_level` decide the level, so the reference's level write is absent. |
| 13 | `vdp_bus_w` | `vdp_io.c:210` | FIFO ring, destination switch, address step: hardware.  CRAM is a masked 16-bit word here, not packed 9-bit; no SAT mirror, pattern-cache marking or mid-line re-render. |
| 14 | `vdp_reg_write` | `vdp_io.c:238` | Narrow subset: mode-4 guard, store, latch rules, IRQ notification.  No palette rebuild, VRAM rearrangement, renderer switch or viewport change.  The latch lines are covered by item 2. |
| 15 | `dma_finish` | `vdp_io.c:276` | End-of-transfer register arithmetic from spec 4.5 (end = source + length, length = 0), as a helper; the order of the three register stores is ours. |
| 16 | `dma_read_word` | `vdp_io.c:288` | 128 KiB window and source-area selection from spec 4.1; two returns instead of the reference's sixteen-entry function table; the I/O area is simplified. |
| 17 | `dma_68k_words` | `vdp_io.c:296` | Read a word, advance by two inside the 17-bit window, write through the data path, store the word address back: the hardware loop from spec 4.1.  No SVP/CD special case. |
| 18 | `dma_fill_bytes` | `vdp_io.c:311` | Destination switch and fill-value source rules from spec 4.6; CRAM/VSRAM in this project's representation.  No SAT mirror, colour update or dirty marking, which is most of the reference body. |
| 19 | `dma_copy_bytes` | `vdp_io.c:345` | Byte copy under the code-bit-4 guard, destination stepped by register 15, source registers written back.  Nine lines; the reference also mirrors SAT writes and marks the tile cache dirty. |
| 20 | `dma_rate` | `vdp_io.c:358` | The four rate pairs of spec 4.2 as ternaries, plus the 161/198 substitution in a helper; the reference has a 2x2 table and does the substitution inline. |
| 21 | `dma_start` | `vdp_io.c:440` | Programming sequence for fill, copy and 68K-bus DMA from spec 4.1/4.6, with the length load factored into `dma_length_from_regs`.  No SVP/CD source branch, no cached control word. |
| 22 | `vdp_write_ctrl` | `vdp_io.c:467` | Two-word command state machine on the published command layout (spec 0); drops the reference's cached second word and the Z80 variant. |
| 23 | `vdp_write_data` | `vdp_io.c:485` | Order (clear pending, frame update, schedule, store, trigger a pending fill) is fixed by spec 2.6/4.6; the scheduling and fill work is in helpers. |
| 24 | `vdp_read_data` | `vdp_io.c:501` | Destination cases and masks from spec 4 (VRAM window, VSRAM at or above 0x50 folded to 0, CRAM 0x0EEE, unused bits from the FIFO entry).  CRAM stays packed here. |
| 25 | `vdp_reset` | `vdp_io.c:535` | Clears this project's state field by field.  The only shared detail is the `0x10000` latch initialisation, covered by item 2. |

### Second look at the five largest of those 25

Read again with the reference counterpart in front of me, looking for anything the first audit
might have passed over.

- **`dma_fill_bytes` (33 lines, `vdp_io.c:311`; reference `vdp_dma_fill`, `vdp_ctrl.c:3245`).**
  Both switch on the low nibble of the code register with cases 0x01/0x03/0x05 and take the VRAM
  fill byte from the entry three positions behind the write index (the entry just written) and
  the CRAM/VSRAM word from the current read position.  That pairing is the hardware rule of
  spec 4.6, and it is the only thing the two bodies share: ours is a `for` loop per case with a
  masked 16-bit store and no SAT mirror, colour update or dirty marking, and the default case
  advances the address once for the whole transfer.  The fill-value source is where the two
  coincide (`(fifo_idx + 3) & 3` then the high byte), which is a fact about which entry the VDP
  latches, not an expression.  Acceptable.
- **`vdp_read_data` (33 lines, `vdp_io.c:501`; reference `vdp_68k_data_r_m5`, `vdp_ctrl.c:2551`).**
  Same four cases.  Differences that matter: ours ORs the unused bits from the current FIFO entry
  for VSRAM, CRAM and the 8-bit VRAM case and leaves the FIFO index alone, the reference does the
  same OR with a complement mask on its packed 9-bit CRAM; our CRAM word keeps the 0x0EEE bits in
  place instead of unpacking to 9 bits and repacking; the VSRAM out-of-range address folds to 0 in
  both.  The 8-bit VRAM case reads the byte at the current address in both: the reference passes
  `addr ^ 1` through its byte-swapping macro, which resolves to the same address.  The expression
  is not shared.
- **`vdp_reg_write` (31 lines, `vdp_io.c:238`; reference `vdp_reg_w`, `vdp_ctrl.c:1579`).**  Both
  start with the same one-line mode-4 guard (registers above 10 ignored while Mode 5 is off), which
  is a register rule from spec 0 and appears in the same place because it must happen before the
  store.  After it the resemblance ends: the reference is a `switch` with a long case per register
  (palette rebuild, VRAM address rearrangement, renderer function pointers, viewport height,
  VC max, IRQ levels), ours is two special cases (register 0 and 1 for the latch) plus a plain
  store and an IRQ notification.  The latch cases are item 2's problem.  Acceptable otherwise.
- **`vdp_bus_w` (27 lines, `vdp_io.c:210`; reference `vdp_bus_w`, `vdp_ctrl.c:2236`).**  Shared:
  store into the ring at the write index, advance the index modulo 4, switch on the low nibble,
  byte-swap on an odd address for VRAM, step the address by register 15.  All of that is the
  hardware write path.  Ours writes the two VRAM bytes individually after the swap rather than a
  word through a pointer, keeps CRAM as a masked 16-bit word, range-checks VSRAM, and has none of
  the reference's SAT mirror, "only write unique data", dirty marking or colour updates.
  Acceptable.
- **`io_write8` / `io_write16` (27 lines each, `io.c:237`/`io.c:265`).**  The reference dispatches
  a `switch` on the page byte with cases for the I/O chip, bus request, reset, CD, time and PSG and
  calls an "unused write" handler otherwise; ours tests the page byte with ifs, covers only the
  three the game uses, and returns silently for the rest.  The sub-conditions (`(addr & 0xE1) ==
  0x01`, odd address for the bus/reset registers) are the decoding facts of spec 6.1, and the word
  form forwards the high byte.  Acceptable.

## Limits

- Structural reading only; no build, no test run, no measurement.
- The comparison cannot prove how a body was produced.  It answers a narrower question: whether
  anything in the current body needs the reference's source to be explained.  For the two items
  above the answer is yes; for everything else, no.
