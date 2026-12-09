# Licence audit, third pass (after the DMA / HV / FIFO / interrupt restructure)

Scope: the four items that `docs/notes/licence_audit_recheck.md` left on its `Still to rewrite`
list, as they stand in the working tree now:

- `src/platform/vdp_io.c`: the DMA update (`vdp_dma_update`, `dma_run_68k_bus`, `dma_run_fill`,
  `dma_run_copy`, `dma_units_per_line`, `dma_available_window`, `dma_grant_for`, `dma_blanking`,
  the `dma_window`/`dma_grant` structs, the `dma_kind` enum, the `dma_line_start`/`dma_frame_h`
  statics), the HV latch (`hv_latched`, `hv_latch_value`, `vdp_read_hv`, `hcounter`, `vcounter`,
  the register-0/register-1 sites, the reset),
- the FIFO scheduler (`fifo_schedule_write`, `fifo_write_start`, `round_up_to_cpu_cycle`,
  `cpu_hold_until`, and `fifo_completion` as its callee),
- `src/platform/vdp.h`: the latch and pending fields,
- `src/platform/sched.c`: `hint_tick`, `vint_point` and the line-261 reload,
- `tests/platform/test_vdp_io.c` `test_irq` and the comment near `tests/platform/test_sched.c:494`,
  which the second audit flagged.

Everything else in those three files was read again for new statics and tables the earlier audits
do not list; the rest of the platform layer was checked only against the first audit's rewrite
list (section "Verdict", below).

Reference: Genesis Plus GX (`$GPGX_SRC/core`, libretro rev `099c962e`).  This note was written by
reading that source, so it is a specification-and-audit artifact only (AGENTS.md rule 11); it
changes nothing in `src/` or `tests/`.

## Method and classes

Unchanged from the first two passes, so that the three notes can be read side by side.  Each
function was read side by side with its counterpart and with the statics it calls, comparing
statement order, decomposition, variable roles, data representation, tables (name, size, order,
values, encoding), distinctive tricks and sentinels, and comments.  No build, no test run, no
measurement.

- **OWN** - nothing in the body needs the reference's source to be explained; what the two sides
  share is a hardware fact or a rule that `docs/hw/platform_spec.md` states in the same terms, and
  the decomposition, representation and order are the project's.
- **SIMILAR** - a reference-specific element remains (a sentinel, a table encoding, a nesting or
  comparison order the hardware does not dictate), but the body is not a statement-for-statement
  copy.
- **TRANSCRIBED** - the body follows one reference function statement by statement: the same
  sub-expressions, in the same order, with the same magic values.

Reference source is described, not quoted; the longest literal shared with it in this note is a
mask value or a member name.

## 1. DMA update

Reference counterpart: the single DMA update function in `core/vdp_ctrl.c` (the body after the
"DMA update function" banner) and the `dma_timing[2][2]` table next to the FIFO tables.

### `vdp_dma_update` (`vdp_io.c:489`) - OWN

A guard, a `switch` and three calls: cache the line context in the two statics, return when
`dma_length <= 0`, then dispatch on `dma_type` to one of three per-type drivers.

The reference has no dispatch at all: one body does every type, and the transfer step is selected
by a jump table looked up with register 23's high nibble at the point of use.  `dma_run_68k_bus`
covers both 68K-bus forms, `dma_run_fill` and `dma_run_copy` cover the other two; the reference
has no per-type function for them.  The switch is therefore the opposite of the reference's
decomposition, and the arithmetic that used to make the correspondence is no longer in this
function.

### `dma_units_per_line` (`vdp_io.c:387`) and `units[4][2][2]` (`:389`) - OWN

Reference: `dma_timing[2][2]`, four numbers, rows ordered active/blank, columns H32/H40, with two
adjustments applied to them afterwards in the update body (halve for the two-slot types, then
replace two of the blanking numbers for the one-slot type only).

Ours is a different object: `units[4][2][2]`, sixteen final numbers, indexed by transfer kind in
the order of spec 4.1 (one-slot 68K, two-slot 68K, fill, copy), then by blanking, then by H40.
The reference's base four numbers appear in it, and so do the six derived ones, but every value is
already resolved; the reference computes them at run time from a two-axis table.  Name, rank,
axis order, axes themselves and encoding all differ.

Are the numbers hardware facts obtainable by measurement?  Yes, all sixteen:

- active rates: arm a transfer of each type at line 0 with the display on and read the address
  and length registers after each line update (spec 4.8 vectors 1-4 and 13-16).  The fill row is
  the same reading taken backwards from the "1 word + 16 fill bytes on the trigger line, 18
  later" observation;
- blank rates: the same with the VBLANK bit set or register 1 bit 6 clear (spec 4.8 vectors 5-12);
- the 161/198 pair is not a special case at all when measured this way: a one-slot 68K transfer
  with the display off simply yields 161 (H32) or 198 (H40) words per line.  The refresh-slot
  explanation is an explanation, not the source of the number.

One trace of the reference's *derivation* is still visible in the values: rows 1 and 3 hold the
same eight numbers (two-slot 68K and copy), and 161/198 appears only in row 0 while the fill row
keeps 166/204.  That is what happens if you halve first and substitute only for the one-slot type,
which is the reference's order of operations.  It is also what per-kind measurement produces, and
spec 4.2 tabulates exactly these four rows with these values, so the shape is explained without
the reference.  Judgement: OWN, with the trace recorded rather than hidden.

### `dma_blanking` (`vdp_io.c:382`) - OWN

One predicate: VBLANK status bit or display bit clear.  The reference spells the same two tests
inline as the row index of its rate table.  This is the definition of "Blank" in spec 4.2, in the
minimal form; there is no decomposition to differ about.

### `struct dma_window` / `dma_available_window` (`vdp_io.c:399`, `:404`) - OWN

Returns `{start, end}` as absolute master-clock times.  The reference computes one duration in a
mutable `cycles` argument and calls it `dma_cycles`; the two endpoints here never exist as a
pair there.

Shared: the two endpoint formulas (end of VBLANK is `(262 - H - 1)` lines from zero; otherwise
one line from the line start) and the fill start offset of `2 * line / rate`, both stated in spec
4.3 and 4.6.  Different: the duration is gone, the VBLANK endpoint is computed once and not
subtracted from the current time, the line start is a parameter instead of the frame loop's
global, and the end is clamped to the start (`limit > start ? limit : start`) so a negative
window cannot exist.  The reference's unsigned wrap for a late update is deliberately not
reproduced; spec 4.3 says a zero or negative budget takes no time.

### `struct dma_grant` / `dma_grant_for` (`vdp_io.c:422`, `:427`) - OWN

Two locals and a three-statement body: span, `fit = span * rate / 3420`,
`units = min(remaining, fit)`, and an end that is either the recomputed time of `units` or the
window end.

The reference's clamp is an `if` that reassigns both `dma_bytes` and `dma_cycles`, then computes
the end unconditionally as start plus duration.  Ours is a min and a two-way end; the "not
clamped" arm reuses the window end instead of adding a duration back.  The mathematics is spec
4.3/4.4; the two quantities are returned as a struct instead of living in two locals.  No mask,
sentinel or comparison order from the reference is left.

### `dma_run_68k_bus` / `dma_run_fill` / `dma_run_copy` (`vdp_io.c:438`, `:454`, `:472`) - OWN

Each is a driver: read the rate for its kind, build the window, take the grant, apply the
type-specific effect, then transfer and finish.  Differences that matter:

- the CPU freeze is `if (grant.end > g_cpu.cycles) g_cpu.cycles = grant.end;` (a maximum); the
  reference assigns the end time to the CPU counter without comparing.  Spec 4.4 says "advanced
  to the end time if that is later";
- only the fill and copy drivers write `dma_end_cycles` and set the busy bit; the reference does
  that in a shared else-branch for both types before the transfer, and computes the end time for
  every type;
- the length is decremented after the transfer and the register block runs inside the
  `units > 0` guard; the reference decrements before the transfer and checks for zero inside the
  same guard;
- fill and copy are separate functions with near-identical bodies.  That duplication is ours (the
  reference folds them together through one function pointer), so it points away from copying,
  but it is the one place in this file where the two type effects could be shared.

The pieces they share with the reference are the spec's four paragraphs, in the only order the
data dependencies allow.  No shared sub-expression survives: no shift by the type's low bit, no
inline 161/198 substitution, no mutable cycle variable, no re-entry of the budget after the
clamp.

### `enum dma_kind`, `dma_line_start`, `dma_frame_h` (`vdp_io.c:17`, `:29-30`) - OWN

The enum names the four kinds of spec 4.1; the reference uses the bare numbers 0..3.  The two
statics cache the line context of the last update so `dma_update_now` (`:510`) can re-enter at the
current CPU time from an arming write or a fill trigger; the reference reaches its frame-loop
globals directly.  A parameter cache is a different mechanism, and it is what lets the drivers
take their context as arguments.

Residual: `dma_start` (`:515`) picks the two 68K-bus kinds with `(vdp.code & 0x06) ? ... : ...`,
the same mask the reference uses for the same two decisions (its DMA-type assignment and its FIFO
byte-access flag).  This is two tokens, in a function the first audit already classed SIMILAR and
accepted, and the mask is the minimal test over the published destination codes (0x01 two-slot;
0x03/0x05 one-slot, spec 4.1).  Recorded in the notes at the end; not a rewrite item.

## 2. HV latch

Reference counterpart: `vdp_hvc_r` in `core/vdp_ctrl.c`, the register-0 and register-1 latch
sites, the Mode-4 entry site, and the reset initialisation of `hvc_latch`.

### `vdp_read_hv` (`vdp_io.c:91`) - OWN

Three statements: if the latch flag is set, return the stored word; otherwise assemble
`(V << 8) | H`.

The reference carries one 32-bit word in which bit 16 means "armed", initialises it to that
sentinel at reset, tests it for non-zero, then branches on Mode 5 (return the low word) against
Mode 4 (keep only the low byte as H) and only otherwise looks the H counter up in its table.  None
of that shape is left: the meaning is carried by a boolean field, the stored word is a plain
16-bit value in the same format a free-running read produces, and the mode question is answered
where the latch is taken and in `hcounter`, not in the read.  The 17th bit, the sentinel
comparison, the mode-4 masking and the interlace/next-line handling are all absent.

### `hcounter` (`vdp_io.c:82`) - OWN

New helper the second audit does not list.  Returns 0 while Mode 5 is off, otherwise dispatches
on register 12 bit 0 to `hcounter_h32`/`hcounter_h40`.  The reference selects a table pointer once
when register 12 is written and then always reads it, including in Mode 4 (where the value still
comes from the table, not from a mode test).  Ours is a per-call mode gate whose Mode-4
answer, zero, is the "H is frozen" rule of spec 7.4 bullet 1.  Different mechanism, different
answer, no shared table.

### `vcounter` (`vdp_io.c:72`) - OWN (body as the second audit read it)

Modulo the frame, then the 0xEA maximum reported as `line - 262` in the low byte.  The reference
converts inside its HV read with an extra next-line test and an interlace shift; ours is a
standalone helper with the NTSC 224-line limit as a named constant.

### Latch sites in `vdp_reg_write` (`vdp_io.c:266-286`) - OWN

Register 0: compute the changed bits, store, and if bit 1 changed while Mode 5 is selected, either
take the latch or release it according to the new value of the bit.  Register 1: on a change of the
mode bit, release the latch and, if the new value selects Mode 5 and register 0 bit 1 is already
set, take it.

The reference nests the same three conditions inside its per-register case, with an additional
machine-model test, and takes the latch with the sentinel or-ed on; we set two fields instead.  The
condition tree is spec 7.4 bullets 2-3, and the change-detection idiom (xor, store, test the bit)
is forced by "changes from 0 to 1".  Deliberate difference: the reference also takes the latch when
Mode 4 is entered; we do not, and spec 7.4 does not ask for it.

### `vdp_reset` (`vdp_io.c:610-627`) - OWN

`memset` of the whole struct, then explicit clears; the latch ends released
(`hv_latched = 0`), not armed with a zero word.  The reference resets its latch to the armed
sentinel, so a Mode 5 read immediately after reset differs between the two implementations.  That
is a behavioural difference, not a licence one, and it should not be "corrected" back: arming the
latch at reset is exactly the representation this rewrite removed.  The spec (7.4 bullet 1) and the
tests do not distinguish the two, because every latch vector passes through Mode 4 or a Mode 5
entry.

## 3. FIFO scheduling

Reference counterpart: the FIFO scheduling block at the top of `vdp_68k_data_w_m5` in
`core/vdp_ctrl.c` (duplicated in the Mode 4 variant), and the slot arithmetic at its end.

### `fifo_write_start` (`vdp_io.c:158`) - OWN

One line, `now < newest ? newest : now`.  Spec 2.3 step 1 is "if the write is at or after N the
starting point is t, otherwise N".  The reference expresses it by reassigning its mutable cycle
variable inside a nested test; here it is a pure function of two times.

### `round_up_to_cpu_cycle` (`vdp_io.c:146`) - OWN

Two lines: add one less than the cycle length, integer-divide, multiply back.  This is the
definition of "the smallest multiple of 7 at or after a time" (spec 2.5, which also lists eight
worked examples), parameterised by `MCLK_PER_CPU_CYCLE` instead of the literal.  The reference
writes the same arithmetic inline against its CPU counter; any implementation of the rule lands on
this expression, which is why the helper is acceptable.  It is generic and intent-named, and it is
no longer embedded in the scheduling test.

### `cpu_hold_until` (`vdp_io.c:152`) - OWN

Rounds, then advances `g_cpu.cycles` only if the result is later.  The reference assigns its CPU
counter unconditionally and has no names for either step.  The guard is spec 2.5's "advanced to";
the two-step split is ours.

### `fifo_schedule_write` (`vdp_io.c:163`) - OWN

Fourteen lines: leave when the FIFO is not schedulable, load the oldest and newest completion
times, one combined conjunction for the full-FIFO hold, then store the completion of a start taken
from the max helper, with the byte width chosen inline.

Gone: the nested newest-then-oldest test, the mutable `cycles` that is reassigned when the FIFO is
not empty and then rebased by subtracting the line start, the slot scan, the table index that
adds the byte-access flag, and the line time that the reference's continuation entries carry.  The
completion itself is now a call into a helper that works in absolute times and wraps explicitly.
Still shared: the ring-predecessor index `(fifo_idx + 3) & 3` (a four-entry ring has one
predecessor), and the width test `(vdp.code & 0x06)` (residual note at the end).

### `fifo_completion` (`vdp_io.c:120`) - SIMILAR, acceptable

Not on the first audit's rewrite list as a separate item, and the body is the one the second
audit read apart from being called with an absolute start.  Ours finds the first in-line offset
strictly after the offset, wraps explicitly, adds a second slot for a word and wraps again; the
reference advances an index over a table whose continuation entries already contain the next
line's time.  Shared: "first slot strictly after; a word takes one more" (spec 2.3 steps 3-4).
Representation, wrap handling and the width argument are ours.

## 4. Interrupt pending flags

Reference counterpart: the H-counter step in the active-line loop of `core/system.c`
(`system_frame_gen`), the reload at the start of line 261, and the two pending statics tested
against the enable registers.

### `vdp.h:18` - OWN

`uint8_t vint_pending, hint_pending;` with 0/1 values, and `hint_tick` (`sched.c:84`) and
`vint_point` (`sched.c:125`) set 1.

The reference stores the *enable bit's value* in the pending byte (0x10 for HINT, 0x20 for VINT)
and tests pending by and-ing it with the enable register, so one byte carries two meanings.  Ours
keeps enable and pending as separate quantities and tests them separately in `vdp_irq_level`
(`vdp_io.c:208`) and `vdp_irq_ack` (`:215`).  That is spec 5.1's rule ("the flag is set regardless
of the enable; the level exists only while the enable is set").  No magic value is left on either
side of the boundary, and the tests now write 1 as well.

### `hint_tick` (`sched.c:84`) - OWN

Ten lines: at zero, reload from register 10, set the flag and report that the level may have
changed; otherwise decrement.  The reference does the same inside its per-line loop and raises
level 4 inline, with no return value.  The reload-then-set order is spec 5.1, the return value is
this project's IRQ model, and the pending value is now a boolean.  `line_start` (`sched.c:95`) uses
the return value in its `changed` accumulator and `vint_point` returns 1 the same way, which has no
reference analogue.

## 5. The two test items the second audit flagged

- `tests/platform/test_vdp_io.c:364-393` (`test_irq`): now sets `vdp.vint_pending = 1` and
  `vdp.hint_pending = 1` and asserts they are 0 or 1.  The 0x20/0x10 sentinels that pinned the
  reference's convention are gone from the test and from `src/`.
- `tests/platform/test_sched.c:492-494`: the comment now reads that "the recorded runs show the
  first HV counter value as 0x9F".  It no longer mentions the reference; 0x9F is the measured value
  and also the project's `RESET_VCOUNTER` (159).  Nothing to change.

No test reads `hv_latched`, `hv_latch_value` or the DMA statics' representation, so the two
restructures are visible to the suite only through behaviour; `dma_length_now()` in
`test_vdp_io.c:762` reads the length registers, not the static.  This pass did not run the suite.

## 6. Verdict

Every function the first audit classified TRANSCRIBED or put on its required or recommended
rewrite list, with the three passes side by side:

| # | function | first audit | second audit | now | basis for "now" |
|---|---|---|---|---|---|
| 1 | `vdp_dma_update` | TRANSCRIBED | TRANSCRIBED | **OWN** | dispatcher (guard, switch, three calls); arithmetic in `dma_available_window`/`dma_grant_for`/per-type drivers; rate from a 4-row table; no shift by type, no inline 161/198, no mutable cycle variable |
| 2 | `vdp_read_status` | TRANSCRIBED | OWN | **OWN** | body matches the second audit's reading; order and masks are its own |
| 3 | `fifo_schedule_write` | TRANSCRIBED | SIMILAR | **OWN** | flattened to one conjunction and a max helper; completion in absolute times; no rebase, scan or table index |
| 4 | `hcounter_h40` + `hsync_runs[19]` (first audit: `run[19]`) | SIMILAR (rec.) | OWN | **OWN** | body matches the second audit's reading; 19 measured durations plus arithmetic against a 3420-entry table |
| 5 | `vdp_read_hv` + latch sites | SIMILAR (rec.) | SIMILAR | **OWN** | flag plus stored word; no `0x10000`, no sentinel test, no mode branch in the read |
| 6 | `io_reset` | SIMILAR (req.) | OWN | **OWN** | body matches the second audit's reading; `memset` plus three named register values, no 16-entry table |
| 7 | `fifo_timing_h32/h40` | copied table (req.) | OWN | **OWN** | `slot_offsets_*`, 16/18 in-line entries, no continuation entries, our names |
| 8 | `hint_tick` | SIMILAR (req.) | SIMILAR | **OWN** | pending flags are booleans; enable and pending are separate quantities |
| 9 | `pad_read` | SIMILAR (rec.) | OWN | **OWN** | body matches the second audit's reading; per-button masks from the published pad table |

Items 1, 3, 5 and 8 were the substance of the second audit's `Still to rewrite` list; items 2, 4,
6, 7 and 9 were already resolved and have not regressed.

**Nothing left to rewrite.**

## 7. Notes on remaining resemblance (not rewrite items)

Recorded so that a later reader does not rediscover them as findings, and so that nobody re-opens
the rewrite to remove them.  Each is either a value the hardware dictates or a name/encoding with
no reference-specific information.

- **The destination-width mask** `(vdp.code & 0x06)` at `vdp_io.c:175` and `:534`.  The reference
  uses the same mask for the same two decisions.  It is the minimal test over the published
  destination codes (0x01 = two slots, 0x03/0x05 = one slot, spec 4.1) and the reference applies
  it with the opposite polarity in the FIFO case, so the shared part is one expression, not a
  shape.  If a future reader wants it gone, a two-line predicate over the destination code
  (`code == 0x01`) with named destination constants is the whole change; no reference knowledge
  is involved.
- **The expanded rate table.**  See section 1: the four rows are spec 4.2's table and all sixteen
  numbers are measured; only the fact that rows 1 and 3 coincide and that 161/198 sits alone in
  row 0 hints at the reference's order of derivation.  Re-keying the table by unit width instead
  of transfer kind would lose the fill row's different blanking rate, so the four-row form is the
  honest one.
- **Member names** `fifo_cycles`, `fifo_idx`, `dma_length`, `dma_src`.  The first two are the
  reference's names for the ring; the last two are the spec's own words for the length and source
  registers.  Renaming is cosmetic and has no licence value.
- **`fifo_completion`** stays SIMILAR/acceptable for the reason the second audit gave: in-line
  offsets with an explicit wrap against the reference's continuation entries.
- **Code-quality, not licence:** `units[4][2][2]` is indexed by the `enum dma_kind` order without
  designated initialisers, so reordering the enum silently changes the rates.  Worth a designator
  or a compile-time check; unrelated to this audit.

## Limits

- Structural reading only.  No build, no test run, no measurement; the numbers in section 1 are
  judged measurable by the procedures of spec 8.3 and the vectors of spec 4.8, not re-measured
  here.
- The comparison cannot prove how a body was produced.  It answers the narrower question the
  project needs: whether anything in the current body needs the reference's source to be
  explained.  For the four items above the answer is no.
