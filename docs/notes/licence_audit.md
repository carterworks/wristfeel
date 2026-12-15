# Licence audit of the platform layer

Scope: `src/platform/*.c` (hand-written native code), compared with the reference emulator
(Genesis Plus GX) sources in `$GPGX_SRC/core`.  This note records the structure of the
comparison and the judgement for each function; it quotes no reference code.  The purpose is
to decide which parts must be rewritten before the platform layer can be called the project's
own work.

The reference is used only as a test oracle.  Its licence allows non-commercial use with
source publication of modifications; the game must not contain code copied from it.  Hardware
facts (numbers, timings, register layouts, bus geometry) are not protected and may be used in a
rewrite; this note separates those from copied expression.

## Method

1. Every function in `io.c`, `sched.c`, `vdp_io.c`, `vdp_render.c`, `run.c`, `bus.c`,
   `m68k_rt.c`, `backend_headless.c` and `backend_sdl.c` was read and compared, by hand, with
   the corresponding part of the reference.  A function was classified as
   - **OWN**: the structure is the project's; at most constants that describe the hardware
     appear in both.
   - **SIMILAR**: the same hardware-mandated steps appear in the same broad order, but the
     expression differs materially (different data representation, different decomposition,
     different variables/tables, an obviously narrower or simplified model).  Such code is
     consistent with independent implementation from a hardware description.
   - **TRANSCRIBED**: the body follows one specific reference function statement for statement:
     the same comparisons in the same order, the same masks and arithmetic, only identifiers
     changed.  This is the class that matters for the licence.
2. Every constant array in those files was listed and compared with reference arrays, and its
   numbers were checked for being hardware facts.
3. Functions that turned out to be SIMILAR but contain one reference-specific representation
   detail were put on a second, recommended list rather than the mandatory one.

The comparison does not prove independent creation; it identifies bodies whose expression is
too close to be explained by the hardware alone.

## Function inventory

### `src/platform/io.c`

| function | class | reference counterpart / reason |
|---|---|---|
| `io_reset` | SIMILAR | `io_ctrl.c:io_reset`. The same sixteen reset values for a USA NTSC Mega Drive appear as a table instead of individual assignments; no per-model branches. The values are register reset facts (see table inventory). Flagged by the integrator; rewrite required by the project decision, so that no doubt remains. |
| `io_set_pad` | OWN | Project API, stores a button mask for a port. |
| `pad_read` | SIMILAR | `input_hw/gamepad.c:gamepad_read`, 3-button branch. The TH=1/TH=0 bit mapping is the published 8-row pad truth table; ours is one condensed expression, with no 6-button counter, no TH latency and no `State` variable. The bit arithmetic is the minimal form of the table. Recommended for the rewrite list only to remove doubt. |
| `port_c_read` | OWN | Port C has no pad; combines the written data register with the control mask. No reference-specific structure. |
| `io_chip_read8` | SIMILAR | `io_ctrl.c:io_68k_read`. Offset dispatch, data ports through the pad rule, other registers return their stored byte. Hardware register map. |
| `io_chip_write8` | SIMILAR | `io_ctrl.c:io_68k_write`. Read-only registers, S-Ctrl mask, stored registers. Hardware register rules. |
| `zbusreq_write` | OWN | Sets one state bit. The reference additionally resynchronises the Z80 and swaps bus handlers; that is not modelled here. |
| `zreset_write` | OWN | Sets one state bit; no Z80 reset model. |
| `z80_read8` | SIMILAR | `mem68k.c:z80_read_byte`. Seven-master-clock bus latency, the `(address >> 13) & 3` decode and the 8 KiB RAM mirror are hardware; the YM2612 is a stub and the lockup case is absent. |
| `z80_write8` | SIMILAR | `mem68k.c:z80_write_byte`, same reasons. |
| `vdp_port` | OWN | VDP mirror/offset decode written for this bus. |
| `vdp_read` | OWN | Port offset switch; no reference structure. |
| `vdp_write` | OWN | Port offset switch. |
| `io_read8` | SIMILAR | `mem68k.c:ctrl_io_read_byte` and the address-block map. The decode rules are hardware (I/O page, `(addr & 0xE0)`, ZBUSREQ page, VDP mirrors); the expression is compact and differs in what it returns for open bus. |
| `io_read16` | SIMILAR | `mem68k.c:ctrl_io_read_word`. Same hardware decode; word duplication of the byte. |
| `io_write8` | SIMILAR | `mem68k.c:ctrl_io_write_byte`. Same hardware decode; odd-byte-only I/O writes. |
| `io_write16` | SIMILAR | `mem68k.c:ctrl_io_write_word`. Same hardware decode; high byte forwarded. |

### `src/platform/sched.c`

| function | class | reference counterpart / reason |
|---|---|---|
| `line_start_time` | OWN | Event-model helper. |
| `vint_point_time` | OWN | Returns the VINT position (770/788), a hardware timing fact. |
| `earliest_event` | OWN | Event selection; no reference equivalent. |
| `next_event_time` | OWN | Event-model helper. |
| `hint_tick` | SIMILAR | `system.c:system_frame_gen`, the H-counter step. The whole content is the hardware down-counter rule (reload at zero and mark pending, otherwise decrement). There is no separable expression beyond the rule. Flagged by the integrator; rewrite required by the project decision (it costs nothing). |
| `line_start` | OWN | The project's event model. It applies the documented line order and status/DMA/HINT rules but has no reference structure (no `m68k_run` per line, no `blank_line`, no viewport bookkeeping). |
| `vint_point` | OWN | Raises the latched VINT flag at the VINT point; the reference does this inside its frame loop. |
| `frame_end` | OWN | Rebases time and advances the frame. |
| `hw_reset` | OWN | Reset phase and refresh deadline are hardware/boot facts (784462 mclk); the function is built around this project's CPU counters, not around the reference's `gen_reset`. |
| `hw_sync` | OWN | Runs events up to the CPU time; no reference equivalent (the reference has a sequential frame function). |
| `hw_irq_ack` | OWN | Forwards to the VDP ack and recomputes the level. |
| `hw_update_irq` | OWN | Schedules an interrupt-level recomputation. |
| `hw_scanline` | OWN | Line from the absolute master clock. |
| `hw_line_mclk` | OWN | Offset in the line. |

### `src/platform/vdp_io.c`

| function | class | reference counterpart / reason |
|---|---|---|
| `line_offset` | OWN | Wraps the line position. |
| `hcounter_h32` | OWN | Formula for the uniform 20-clock H32 counts; derived from the hardware counter, not from an array. |
| `hcounter_h40` | SIMILAR | `hvc.h:cycle2hc40`, run-length form. The 16/8/8-clock regions and the 19 run lengths reproduce that table's measured values; the compression is ours (the reference stores one entry per master clock). Recommended for rewrite because the numbers and the chosen region are the same. |
| `vdp_read_hv` | SIMILAR | `vdp_ctrl.c:vdp_hvc_r`. Same free-running/latched decision and the same 17-bit latch sentinel (`0x10000`, a representation choice, not a hardware value); the vertical count comes from the project's scheduler, Mode 4 freezes only H, and interlace is not modelled. Recommended for rewrite. |
| `fifo_frame_update` | OWN | Detects the frame rebase and clears the FIFO schedule; the reference clears it at the top of its frame function. |
| `fifo_display_active` | OWN | The hardware condition for FIFO scheduling. |
| `fifo_completion` | SIMILAR | The slot-snap part of `vdp_ctrl.c:vdp_68k_data_w_m5`. Ours wraps to the next line explicitly; the reference encodes the next line in extra table entries. Same algorithm, different expression. Coupled to the FIFO tables. |
| `fifo_schedule_write` | **TRANSCRIBED** | `vdp_ctrl.c:vdp_68k_data_w_m5` (the FIFO scheduling block, duplicated in `vdp_68k_data_w_m4`). Same order and arithmetic: compare with the newest entry, compare with the oldest, round the oldest completion up to a CPU-cycle multiple, take the newest completion, snap to the next slot, store the completion of the slot chosen by the byte-access width. Only the names and the `max` guard differ. |
| `vdp_read_status` | **TRANSCRIBED** | `vdp_ctrl.c:vdp_68k_ctrl_r`. Same order and masks: clear DMA-busy after the end time, copy the latch, clear the command latch, clear SOVR/SCOL with the same mask, set the FIFO-empty bit, else the FIFO-full bit, force VBLANK when display is off, compute HBLANK over the same windows. Ours differs in the VINT source (latched flag instead of a cycle comparison) and omits the instruction-cost adjustment. |
| `vdp_irq_level` | OWN | Single priority function (VINT level 6 over HINT level 4); the reference has no equivalent, the levels are set at the event sites. |
| `vdp_irq_ack` | SIMILAR | `vdp_ctrl.c:vdp_68k_irq_ack`. The VINT-first / else-HINT clear rule is hardware; ours only updates the pending flags and lets the caller recompute the level, instead of setting level 4 or 0. |
| `vdp_bus_w` | SIMILAR | `vdp_ctrl.c:vdp_bus_w`. Same destination switch and address rules; CRAM is kept as a masked 16-bit word instead of a packed 9-bit word, VSRAM is masked and range-checked, and the SAT copy, pattern cache and mid-line re-render are absent. |
| `vdp_reg_write` | SIMILAR | `vdp_ctrl.c:vdp_reg_w`. A narrow subset: mode-4 register guard, store, HVC latch rules, IRQ-level notification. The reference has palette remapping, VRAM re-arrangement, renderer changes, mid-line re-render and many per-register side effects that this port does not implement. |
| `dma_length_from_regs` | OWN | Length-or-0x10000, a hardware rule. |
| `dma_finish` | SIMILAR | The end-of-transfer register block of `vdp_ctrl.c:vdp_dma_update`. Same hardware rule (source += original length, length = 0); expressed as a helper. |
| `dma_read_word` | SIMILAR | The source-area selection of the reference's `dma_func` table. Same 128 KiB window and work-RAM handling; the I/O sub-cases are simplified. |
| `dma_68k_words` | SIMILAR | `vdp_ctrl.c:vdp_dma_68k_ext` / `vdp_dma_68k_ram`. The loop is the hardware rule: read a word, advance by two, wrap in the 128 KiB window, write through the data path, write the word address back. No distinctive expression beyond that. |
| `dma_fill_bytes` | SIMILAR | `vdp_ctrl.c:vdp_dma_fill`. Same destination switch and the same fill-value source rules; CRAM/VSRAM are stored in this project's representation. |
| `dma_copy_bytes` | SIMILAR | `vdp_ctrl.c:vdp_dma_copy`. Same byte-copy rule and source-register update. |
| `dma_rate` | SIMILAR | The rate selection in `vdp_ctrl.c:vdp_dma_update` and `dma_timing`. The numbers are hardware; ours is a function with ternaries instead of a table. |
| `vdp_dma_update` | **TRANSCRIBED** | `vdp_ctrl.c:vdp_dma_update`. Same order and arithmetic: pick the rate, halve it for the two-slot types, apply the 161/198 display-off values, add two slots for a fill, choose the blanking/whole-frame budget or the one-line budget, compute units, clamp to the remaining length and recompute the budget, set the end time, freeze the CPU for 68K-bus DMA (or set busy), transfer, and finish the registers. Ours uses 64-bit counters, a `dma_rate` helper and a separate finish helper, and clamps a negative budget instead of wrapping it. |
| `dma_update_now` | OWN | Calls the update at the current CPU time. |
| `dma_start` | SIMILAR | The DMA switch in `vdp_ctrl.c:vdp_68k_ctrl_w`. Same programming sequence for fill, copy and 68K-bus DMA, with the length load factored out. |
| `vdp_write_ctrl` | SIMILAR | `vdp_ctrl.c:vdp_68k_ctrl_w`. Same two-word command state machine and the same masks because they are the published command layout; ours drops the cached second word of a long write and the FIFO byte-access tail. |
| `vdp_write_data` | SIMILAR | `vdp_ctrl.c:vdp_68k_data_w_m5`. Same order of effects (clear command latch, schedule FIFO, store, trigger a pending fill) with the scheduling and fill work in helpers. |
| `vdp_read_data` | SIMILAR | `vdp_ctrl.c:vdp_68k_data_r_m5`. Same destination cases and masks (VRAM window, VSRAM 11 bits, CRAM unused bits, 8-bit VRAM); CRAM is kept as a masked 16-bit word instead of being unpacked. |
| `vdp_reset` | SIMILAR | `vdp_ctrl.c:vdp_reset`. Clears this project's state; the only reference-specific detail is the same armed-latch sentinel, which is covered by the `vdp_read_hv` item. |

### `src/platform/vdp_render.c`

All functions are **OWN**.  The file is a small per-pixel renderer (about 260 lines) built on
hardware facts: plane sizes, name-table bit layout (priority/flip/palette/tile), sprite
attribute layout and limits, shadow/highlight operator codes, and the 3-bit-to-8-bit colour
weights.  The reference renderer is a different design (about 5000 lines with pattern caches,
per-mode lookup tables and pre-compiled span routines).  No array or function body matches.

| function | class |
|---|---|
| `vram16` | OWN |
| `screen_h40` | OWN |
| `vdp_display_width` | OWN |
| `plane_width_cells`, `plane_height_cells` | OWN (the `{32,64,32,128}` cell table is a hardware fact; see inventory) |
| `color_normal`, `color_shadow`, `color_highlight`, `cram_color` | OWN |
| `plane_pixel` | OWN |
| `sprite_pixel` | OWN |
| `vdp_render_line` | OWN |

### `src/platform/run.c`, `bus.c`, `m68k_rt.c`, backends

All **OWN**.

- `run.c`: `usage`, `value_of`, `run_parse_args`, `run_begin`, `fill_snapshot`, `run_frame_done`,
  `run_pad`, `run_end`.  This is the project's command line, movie and snapshot interface
  (docs/DESIGN.md sections 8 and 12); the snapshot layout is shared with the oracles by the
  project's own format.
- `bus.c`: `bus_load_rom`.  ROM loading for this project's memory map.
- `m68k_rt.c`: `m68k_set_sr`, `m68k_sync`, `m68k_irq`, `m68k_find`, `m68k_jump`, `m68k_resume`,
  `m68k_run`, `m68k_trap`, `m68k_trap_unknown`, `m68k_trace`.  This is the call-based runtime
  for statically translated code, not the reference's 68000 core.  The interrupt frame and the
  autovector are 68000 facts; the 44-cycle entry cost is this project's convention (the
  reference uses a phase-dependent 50..59 cycles, a known and documented difference).
- `backend_headless.c`: `plat_init`, `plat_shutdown`, `plat_present`, `plat_poll_pad`,
  `plat_quit_requested`, `plat_audio_submit`, `plat_pace_frame`.
- `backend_sdl.c`: `key_button_mask`, `toggle_fullscreen`, `open_first_controller`,
  `pump_events`, `open_audio`, `plat_init`, `plat_shutdown`, `plat_present`, `plat_poll_pad`,
  `plat_quit_requested`, `plat_audio_submit`, `plat_pace_frame`.  Plain SDL host code.

## Constant arrays

| array | length | encodes | same numbers in the reference? | hardware fact? |
|---|---|---|---|---|
| `fifo_timing_h32[16]` (`vdp_io.c`) | 16 ints | master-clock offsets in an H32 line at which one FIFO byte access is consumed: 230, 510, 810, 970, 1130, 1450, 1610, 1770, 2090, 2250, 2410, 2730, 2890, 3050, 3350, 3370 | yes: `vdp_ctrl.c:fifo_timing_h32[]`, first 16 entries, same order, same array name; the reference continues with 12 next-line entries | yes, VDP access-slot timings. Measure black-box by writing one word/CRAM entry from an empty FIFO at every line offset and polling the FIFO-empty status bit: the completion time is piecewise constant, and its steps are the slot table (with one extra slot for a VRAM word). |
| `fifo_timing_h40[18]` (`vdp_io.c`) | 18 ints | same for H40: 352, 820, 948, 1076, 1332, 1460, 1588, 1844, 1972, 2100, 2356, 2484, 2612, 2868, 2996, 3124, 3364, 3380 | yes: `vdp_ctrl.c:fifo_timing_h40[]`, first 18 entries, same name; the reference continues with 12 next-line entries | yes; same measurement. |
| `run[19]` (`hcounter_h40`) | 19 bytes | run lengths, in master clocks, of H-counter values 0xE5..0xF7 in the HSYNC-low part of an H40 line: 16, 17, 20, 20, 20, 18, 20, 20, 20, 19, 19, 20, 20, 20, 18, 20, 20, 20, 17 | the reference has no run array, but `hvc.h:cycle2hc40[3420]` has exactly these run lengths in this order | yes, H-counter timing. Measure by reading the HV counter at every master-clock position of a line and run-length encoding the low byte. |
| `reset_value[16]` (`io_reset`) | 16 bytes | I/O chip register reset values: A0, 00, 00, 00, 00, 00, 00, FF, 00, 00, FF, 00, 00, FB, 00, 00 | no array in the reference; the same 16 values appear as individual assignments in `io_ctrl.c:io_reset` | yes, register reset values. A0 = USA (bit 7), NTSC (bit 6 = 0), no CD unit (bit 5), no boot ROM; FF at registers 7 and A, FB at register D; everything else 0. Measure by reading all 16 registers immediately after reset. |
| `cells[4]` (`plane_width_cells`, `plane_height_cells`) | 4 ints each | plane width/height in cells for register 16's low/high two bits: 32, 64, 32, 128 | no array with these numbers; the reference uses shift/mask tables (`{6,7,0,8}` and `{0x0F,0x1F,0x0F,0x3F}`) for the same hardware encoding | yes, playfield size encoding. Measure by writing register 16 and observing where plane A/B wrap. |

No other constant arrays exist in the nine files.

## Rewrite list

Ordered by size.  "Required" means the body is a transcription or a table with the reference's
name and numbers; "recommended" means SIMILAR with one reference-specific representation
detail, cheap to include in the same rewrite.  Line counts are source lines including the
function's braces and its table, as it stands today.

| # | item | file | lines | class | priority |
|---|---|---|---|---|---|
| 1 | `vdp_dma_update` | `vdp_io.c` | 43 | TRANSCRIBED | required |
| 2 | `vdp_read_status` | `vdp_io.c` | 28 | TRANSCRIBED | required |
| 3 | `fifo_schedule_write` | `vdp_io.c` | 18 | TRANSCRIBED | required |
| 4 | `hcounter_h40` (including `run[19]`) | `vdp_io.c` | 18 | SIMILAR | recommended |
| 5 | `vdp_read_hv` | `vdp_io.c` | 17 | SIMILAR | recommended |
| 6 | `io_reset` (including `reset_value[16]`) | `io.c` | 16 | SIMILAR | required |
| 7 | `fifo_timing_h32[16]`, `fifo_timing_h40[18]` | `vdp_io.c` | 10 | copied table (same name and numbers) | required |
| 8 | `hint_tick` | `sched.c` | 10 | SIMILAR | required |
| 9 | `pad_read` | `io.c` | 10 | SIMILAR | recommended |

Mandatory: items 1, 2, 3, 6, 7, 8 = **125 lines**.
Recommended: items 4, 5, 9 = **45 lines**.
Total concerned: **170 lines** out of 1942 lines of platform C.

## Notes on the remaining resemblance

- `fifo_completion` (28 lines) uses the two FIFO tables and the same slot-snap rule.  Its
  expression is ours (explicit line wrap instead of continuation entries).  It does not need a
  rewrite on its own, but it must be kept consistent with the rewritten tables.
- `vdp_write_ctrl`, `vdp_write_data`, `vdp_read_data`, `vdp_bus_w`, `dma_start`,
  `dma_68k_words`, `dma_fill_bytes`, `dma_copy_bytes`, `dma_rate`, `dma_finish`,
  `vdp_irq_ack` and `vdp_reg_write` necessarily follow the published VDP command layout,
  destination codes, source-window arithmetic and 128 KiB DMA window.  They use this
  project's data representation and decomposition; no reference-specific trick (cached
  control word, SAT mirror, pattern cache, mid-line re-render) is present.  They are SIMILAR
  and are not on the list.
- `vdp_reset` shares the armed-latch sentinel with `vdp_read_hv`; if `vdp_read_hv` is rewritten
  with a separate latch flag, the sentinel in `vdp_reset` and `vdp_reg_write` changes with it.
- The reset values, the FIFO slot times, the H-counter runs, the VINT positions, the HBLANK
  windows and the DMA rates are measurable hardware facts.  A clean-room rewrite will
  legitimately reproduce the same numbers; what the rewrite removes is the copied expression
  (statement order, masks, table names), not the facts.

## Limits

- Classification is structural and made by reading both sides.  It cannot prove that a body
  was typed from the reference; it only identifies bodies where independent expression is not
  a plausible explanation.
- The audit covers the nine listed `.c` files only.  Headers (`vdp.h`, `hw.h`, `m68k.h`,
  `bus.h`, `platform.h`, `run.h`, `movie.h`, `snapshot.h`, `trace.h`) contain no copied bodies;
  their constants (3420, 262, 7, 224) are hardware/project facts.
- `docs/hw/gpgx_behaviour.md` is a description of the reference's behaviour.  It is a
  specification, not code; the rewrite specification (`docs/hw/platform_spec.md`) uses it for
  facts and cites its sections.

## Round 2-1 row recolour (2026-12-15)

What existed and was deleted: the specification-side worker, who reads the reference's source,
made a scratch copy of the platform files with the row recolour added, under
`build/work/round2-1-spec/fixed/` in its own worktree, and built the binary `game_probe_fixed`
from it.  Both were deleted on 2026-12-14 at 22:47 and 22:48; the probe's output `game_fixed.out`
was kept.  Since then the rule for that side is that it never changes platform or game behaviour
in any file, scratch copies included (docs/briefs/spec-side.md).

An earlier platform patch for the same rule carried a reference function name.  The name reached
it through a paragraph of the specification and through the brief given to its worker.  That
patch was discarded: it is not on main and not in this pass.

The correction that lands (the row-recolour patch of this pass) was written by a different
worker, started with no earlier context.  By the orchestrator's record of the briefs issued, its
brief pointed at section 11 of docs/hw/platform_spec.md and at the platform files, and named
neither that paragraph, nor the earlier patch, nor the record of line hashes.  An independent
reading had judged section 11 to describe behaviour only, with no reference names.

Against the recorded line hashes of the deleted copy, kept outside the tracked tree, the landed
patch matches 2 of 72 added lines, both generic (a loop header over a row's pixels and a row
pointer into the picture buffer); the discarded patch matched 3 of 60.

No filesystem fact can show that a worker did not open another worktree; what can be shown is
only that no brief pointed there.
