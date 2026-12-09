# Z80 static translator

The Z80 sound program is translated ahead of time to C, the same way the 68000
is: one C statement sequence per instruction, no fetch-decode-execute loop at
run time.  This document is the design, the runtime contract, and the measured
facts about the driver image.

Status: the translator, the runtime header and the unit tests exist and pass
(`./dev check-z80`).  The runtime is **not linked into the game yet**; wiring
the bus, the YM2612 and the DAC is a later task.

## 1. The image

The 68000 loader at `0x0C979A` copies two adjacent ROM ranges into Z80 RAM:

| step | ROM source | Z80 destination | bytes |
|---|---|---|---|
| first copy | `0x0CC599` | `0x0000` | `0x2DC` (732) |
| second copy | `0x0CC875` | `0x02DC` | `0x137F` (4991) |

The sources are adjacent (`0x0CC599 + 0x2DC = 0x0CC875`), so the uploaded image
is one contiguous 5723-byte (`0x165B`) region at `0x0CC599`.  It is copied raw
(no decompressor), with a read-back verify per byte.

How this was verified, independently of the note in `docs/notes/z80_driver.md`:

- `db/z80/image.txt` records the ROM source, base, size, SHA-1 and name; the
  translator extracts the bytes and fails if the SHA-1 is not
  `fef63d6eeb80a73f8d86b6070bc461b44b10d071`.
- `tests/z80/check.py` decodes the six loader instructions at `0x0C97B8`,
  `0x0C97BE`, `0x0C97C4`, `0x0C97CE`, `0x0C97D4`, `0x0C97DA` with the project's
  68000 decoder and checks the two source addresses, the two destinations and
  the two `dbf` counts (`0x2DB`, `0x137E`), then that the counts plus one sum to
  the image size and the sources are adjacent.  A changed ROM or a changed
  loader fails the check.
- The 256-byte prefix occurs exactly once in the ROM, at `0x0CC599` (recorded
  in `db/z80/notes.md`; the check does not need it because the SHA-1 pins the
  whole image).

Nothing from the ROM is committed.  `build/gen/z80/z80_driver.c` is a build
product and contains the image bytes because the guard compares Z80 RAM with
them; `rom/` and `build/` stay gitignored.

## 2. Files

| path | role |
|---|---|
| `tools/z80/decode.py` | decoder: every documented Z80 instruction, `Unsupported` for the rest |
| `tools/z80/analysis.py` | recursive traversal, code/data split, access attribution |
| `tools/z80/emit.py` | one emitter per instruction family; flags and operands |
| `tools/z80/program.py` | whole-program and single-instruction C generation, the two flows |
| `tools/z80/translate.py` | command line: image, analysis report, driver, `--one`, `--coverage` |
| `db/z80/image.txt` | ROM source, base, size, SHA-1, name |
| `db/z80/entries.txt` | entry points with a one-line reason |
| `db/z80/selfmod.txt` | the operand bytes the driver patches, with the patching routine |
| `db/z80/indirect.txt` | resolved indirect targets (empty: there are none) |
| `db/z80/notes.md` | the analysis facts, addresses only |
| `src/platform/z80.h` | `struct z80`, `struct z80_image`, flag helpers, `Z80_CHECK` |
| `src/platform/z80_rt.c` | reset, image guard, run loop, interrupts, trap |
| `tests/z80/` | decoder table, 47 hand-assembled programs, C harness |
| `mk/z80.mk` | `check-z80` and the driver generation rule |

## 3. Decoder

`decode(data, addr, base=0)` returns an `Insn` with the address, length, op,
operands, condition, target, documented T-states and the number of M1 cycles
(for R).  It handles the unprefixed table, `CB`, `ED`, `DD`, `FD` and
`DDCB`/`FDCB`.

Documented means the Zilog Z80 CPU User Manual plus the documented prefixed
forms.  The following are refused with `Unsupported`, never guessed:

- `CB 30-37` (`SLL`);
- the `IXH`/`IXL` register forms (`DD 24`, `DD 44`, `DD 7C`, `DD 84`, ...);
- `ED 70`, `ED 71`, `ED 77`, `ED 7F` and the undefined `ED` opcodes (`NONI`);
- a prefix before another prefix, and a prefix on an opcode that a real Z80
  would only treat as "prefix ignored" (`DD 76`, `DD 33`, ...);
- `DDCB`/`FDCB` with a register destination (`op & 7 != 6`).

The decoder table in `tests/z80/decode_cases.py` has 260 hand-written
encodings covering every prefix group, every condition, every ALU operation,
the 16-bit forms and the block instructions, plus 27 encodings that must be
refused.  `--coverage` additionally decodes and emits every documented encoding
of every group: 716 functions, all compiled with `-Wall -Wextra -Werror -O2`.
That is the proof that every documented instruction has an emitter, not only
the 360 the driver uses.

Counts: main table 252 standalone encodings (plus the four prefix bytes), CB
248, ED 76, DD 39, FD 39, DDCB 31, FDCB 31; total 716.

## 4. Analysis

`analyze(image, base, entries)` walks from the entries with a shadow call stack
(a `ret` returns to the instruction after its `call`) and constant values of
HL, HL', IX, IY, BC and DE.  The constants are what let it name the YM ports,
the bank register and the mailbox instead of reporting "somewhere".  The walk
is path-sensitive; `MAX_STATES` makes a state explosion a loud failure instead
of a hang.  The report is `build/z80/analysis.txt`.

### Results for this driver

| item | value |
|---|---|
| image | 5723 bytes |
| code | 732 bytes, `0x0000-0x02DB`, every byte covered |
| data | 4991 bytes, `0x02DC-0x165A`, never reached by the walk |
| instructions | 360 |
| unreached bytes inside the code range | 0 |
| entries | `0x0000` reset, `0x0038` work |
| calls / returns | 13 / 8 |
| indirect transfers | none (`jp (hl)`, `jp (ix/iy)`, computed call: 0) |
| push+ret dispatchers | none |
| `in`/`out` instructions | 0 |
| code writes (self-modifying) | 28 operand bytes in 4 blocks |
| bank register writes | 63 |
| YM `0x4000-0x4003` accesses | 15 |
| PSG `0x7F11` accesses | 0 |
| mailbox `0x1FEA-0x1FFF` accesses | 113 (the `ldir` clear expands to 42) |

### Interrupt entries

The image contains **no `ei` and no `im`**, and the reset path starts with three
`di`.  The Z80's reset interrupt mode is IM 0, and the driver never changes it.
`0x0038` is both RST 38 and the work loop: it is reached by fall-through from
`0x0030-0x0037` (the init path clears `0x1FFF` and `0x1FFE` and continues into
`0x0038`), and it is the right IM 1 vector if anything ever enables interrupts.

`0x0066` is **not** an NMI handler.  It is the `jr z` instruction inside the
streaming routine at `0x0064`; the image has no NMI handler at all.  The
translator still has a `0x0066` label because the routine is reached by
fall-through, so an NMI would run that code as the real CPU would, with the
current flags.  The driver never enables interrupts, so this is not reachable
in normal operation; a platform that raises NMI would get the streaming code,
not a handler.

### Self-modifying operands

Two routines patch the immediate operand bytes of `ld (hl),n` instructions:

- `0x0274` reads `0x1FF6` (slot A's bank byte), rotates it with `rrca`, and
  writes the rotated bytes to `0x0117, 0x0087, 0x0119, 0x0089, ... 0x0123,
  0x0093` (14 bytes).
- `0x02A8` reads `0x1FEC` (slot B's bank byte) and writes `0x0171, 0x006E,
  0x0173, 0x0070, ... 0x017D, 0x007A` (14 bytes).

The full list is `db/z80/selfmod.txt`, one byte per line with the patching
routine.  The translator checks both directions: every byte the analysis sees
written must be listed, and every listed byte must be an operand byte of a
translated instruction and must be written.  The generated code for those
`ld (hl),n` instructions reads the operand from RAM at run time; the opcode
byte stays baked and guarded.

### Ports and memory map

- Ports: none.  All I/O is memory-mapped; the PSG at `0x7F11` is never touched
  by this driver.
- Bank register `0x6000`: seven groups of nine writes, one per byte of the
  9-byte bank value: `0x006D-0x007D`, `0x0086-0x0096`, `0x00FD-0x010D`,
  `0x0116-0x0126`, `0x0170-0x0180`, `0x0189-0x0199` and `0x0263-0x0272`.
  The routine at `0x0260` is the one called with `hl = 0x6000`; the six groups
  inside the streaming loops write the same register from the patched
  operands.
- YM `0x4000-0x4003`: `0x4000` is the register-select latch and status port
  (bit 7 busy), `0x4001` is the data port.  Accesses: `0x001F` read,
  `0x0028` write, `0x002D` write (init); `0x00A1` read (busy), `0x00A5` write,
  `0x00A8` write; the same triple at `0x0131/0x0135/0x0138` and
  `0x01A4/0x01A8/0x01AB`; and `0x01DE` read, `0x01E7` write, `0x01EB` write
  (the `0x2B`/DAC path at the end of the work loop).
- Mailbox: slot A is `0x1FEA-0x1FF3`, slot B is `0x1FF4-0x1FFD`, the kick byte
  is `0x1FFE`, the busy flag is `0x1FFF`.  The init path clears
  `0x1FEA-0x1FFF` with the `ldir` at `0x0011`; the per-slot routine at
  `0x01F4` reads the 10-byte record; `0x022C` steps the banked window pointer
  at `(ix+7)/(ix+8)`; `0x01D9` writes the `0x2B`/DAC values and clears
  `0x1FFF`.

## 5. Generated code

`build/gen/z80/z80_driver.c` contains:

- `z80_image_bytes[]`: the 5723 bytes translated from (build product, used by
  the guard);
- `z80_image_mutable[]`: the 28 allowed operand bytes;
- `z80_driver_image`: base `0x0000`, size `0x165B`, code end `0x02DC`, the
  bytes, the mutable ranges and the run function;
- `void z80_driver_run(struct z80 *z)`: the translated program.

Every instruction is a label and a block:

```c
L_0064: Z80_CHECK(0x0064);
  {
    z80_inc_r(z, 1);
    z->a = z->e;
    z->cycles += 4;
  }
```

`Z80_CHECK(pc)` stores the current instruction address in `z->pc`, returns when
the T-state budget is spent, and returns when an interrupt or NMI is due so the
run loop can deliver it; otherwise it clears the one-instruction EI delay and
falls through.  The instruction's T-states are charged at the end of the block
(or before a transfer), so the total is the sum of the documented costs.

Control flow stays inside the function: `jr`/`jp` are `goto`, a `call` pushes
the return address and `goto`s the target, and `ret` pops into `z->pc` and
returns to the runtime, which re-enters `z80_driver_run` through the resume
switch.  That keeps the C stack flat and makes every instruction boundary a
resume point.  The switch at the top of `z80_driver_run` has one case per
translated instruction; an unknown target is a `TRAP z80`.

### Flags

S, Z, H, P/V, N and C are computed from the documented arithmetic.  The two
undocumented flag bits are the part a reference core will check, so here is
exactly what this translator does:

- **8-bit ALU results** (ADD, ADC, SUB, SBC, AND, OR, XOR, INC, DEC, NEG, DAA,
  and the CB rotates/shifts): F3/F5 are copies of result bits 3 and 5.
- **CP**: F3/F5 are copies of the *operand* bits 3 and 5, not the result.
- **BIT b,r**: F3/F5 are copies of the tested value's bits 3 and 5; S is set
  only for `bit 7` when the bit is 1; P/V is a copy of Z; H is set, N is clear,
  C is preserved.
- **RLCA/RRCA/RLA/RRA, CPL, SCF, CCF**: F3/F5 are copies of A's bits 3 and 5
  (for SCF/CCF this replaces the old F3/F5; it is not ORed with them).
- **ADD/ADC/SBC HL,rr**: F3/F5 are copies of the high byte of the result.
- **LDI/LDD**: S/Z/C are preserved; H = N = 0; P/V = (BC != 0); F3/F5 are the
  bits of A + the transferred byte.
- **CPI/CPD**: S/Z/H/N come from A - value; P/V = (BC != 0); C is preserved;
  F3/F5 come from A - value - H.
- **INI/IND/OUTI/OUTD**: S is B's bit 7, Z is (B == 0), N is the transferred
  byte's bit 7, H/C are set when value + (C + 1 or C - 1) (for IN) or value + L (for
  OUT) exceeds 255, P/V is the parity of `(k & 7) ^ B`, F3/F5 are B's bits 3
  and 5.
- **LDI/LDD/CPI/CPD/INI/IND/OUTI/OUTD** repeat by re-entering the instruction
  label, so the repeat's R increment and 5 extra T-states happen per iteration.

Not modelled: the WZ/MEMPTR register.  In particular `BIT b,(HL)` and
`BIT b,(IX+d)` take F3/F5 from the byte read, not from the high byte of the
internal address; a reference core may disagree there.  The Q flag and the
undocumented latch that affects SCF/CCF on some cores are not modelled.

### Timing

Costs are the documented T-states, including the prefix bytes:

| group | examples |
|---|---|
| 8-bit register ops | 4; `(hl)` forms 7; `ld (hl),n` 10; `inc/dec (hl)` 11 |
| 16-bit | `ld rr,nn` 10; `inc/dec rr` 6; `add hl,rr` 11; `ld (nn),hl` 16 |
| control | `jp` 10; `jr` 12; `jr cc` 12 taken / 7 not; `djnz` 13 / 8; `call` 17; `call cc` 17 / 10; `ret` 10; `ret cc` 11 / 5; `rst` 11 |
| stack | `push` 11; `pop` 10; `ex (sp),hl` 19 |
| CB | 8; `(hl)` 15; `bit (hl)` 12 |
| ED | `in/out (c)` 12; `adc/sbc hl,rr` 15; `ld (nn),rr` 20; `neg` 8; `retn/reti` 14; `im` 8; `ld a,i/r` 9; `rrd/rld` 18 |
| block | 16 per iteration; 21 when the repeat condition holds (5 extra) |
| DD/FD | `add ix,rr` 15; `ld ix,nn` 14; `ld (nn),ix` 20; `inc/dec ix` 10; `(ix+d)` forms 19-23; `push ix` 15; `pop ix` 14 |
| DDCB | rotate/shift/res/set `(ix+d)` 23; `bit` 20 |

The R register increments by the number of M1 cycles: 1 for an unprefixed
instruction, 2 for any prefixed one (including DDCB).  HALT's idle fetches do
not increment R.

## 6. Time and resume model

The platform runs the Z80 in slices interleaved with the 68000:

```c
z80_run(&z80, 488);   /* one scanline's worth of T-states */
```

`z80_run(z, tstates)` sets `budget_end = z->cycles + tstates`, then calls
`z->run(z)` (the generated `z80_driver_run`) repeatedly until the budget is
spent.  The budget is a **lower bound**: the Z80 stops at the first instruction
boundary at or after it, so a slice can overshoot by the length of one
instruction (at most 23 T-states for a DDCB form, 21 for one block iteration).
Total T-states do not depend on how the run is sliced; `tests/z80` proves it by
splitting a program at every one of its 31 instruction boundaries and comparing
the final state and the total T-states.

Resume is a `switch (z->pc)` at the top of `z80_driver_run` that jumps to the
translated instruction's label.  This is dispatch into ahead-of-time translated
code, not interpretation: there is no byte fetch, no opcode decode and no
table of handlers at run time.  `z80_run` re-enters the function after a `ret`,
an indirect jump, a `halt`, an interrupt, or a budget stop.

- **HALT**: sets `z->halted`, `pc = next`, charges 4 T and returns.  `z80_run`
  advances the halted CPU in 4-T units until the budget; an IRQ or NMI clears
  `halted` and is delivered at that boundary.
- **EI**: sets IFF1 = IFF2 = 1 and `ei_delay = 1`.  The next instruction
  boundary clears the delay without accepting an interrupt; the boundary after
  that may accept.  This is the documented one-instruction delay.
- **DI**: clears IFF1 and IFF2 immediately.
- **IRQ**: `z80_irq(z, asserted)` sets the level.  At an instruction boundary
  with IFF1 set and no EI delay, `z80_run` accepts it: push PC, clear IFF1 and
  IFF2, charge 13 T, then IM 1 gives `0x0038`, IM 2 gives `(I << 8) | z80_int_ack(z)`.
  IM 0 would have to execute an opcode from the data bus, so it traps.
- **NMI**: `z80_nmi(z)` sets the edge.  Delivery pushes PC, copies IFF1 to
  IFF2, clears IFF1, charges 11 T and jumps to `0x0066`.
- Interrupt delivery happens before the budget check in `z80_run`, so an
  interrupt is never starved by a slice boundary; it can overshoot the budget
  by 13 T-states.

## 7. The code-in-RAM guard

The translated code is valid only while Z80 RAM holds the bytes it was
translated from.  The runtime enforces this in three places:

1. **Load**: `z80_image_loaded(z)` compares all 5723 bytes of Z80 RAM with
   `z80_driver_image.bytes` through `z80_read8`.  The first difference is
   `TRAP z80 pc=...: image mismatch at XXXX: got .. want ..` and `exit(3)`.
   Only on success does it set `z->run` and `z->image_ok = 1`.  The platform
   must call it after the 68000 loader has copied the image and before the
   first `z80_run`.
2. **Run**: `z80_run` traps if `image_ok` is false or `run` is NULL.  There is
   no fallback and no interpretation path.
3. **Writes**: every write into Z80 RAM, from the Z80 itself and later from the
   68000 through the platform, must go through `z80_code_write(z, addr)` before
   the store.  While the image is not yet verified (the loader window) it allows
   everything.  After verification, a write in `[base, base + code_end)` that
   is not in a declared mutable operand range traps with
   `write into translated code at XXXX`.  Writes to the data area, the
   mailbox, the stack, the YM, the bank register and the PSG are allowed.

The 28 mutable operand bytes are `db/z80/selfmod.txt`.  The generated code for
the instructions that own them reads the operand from RAM at run time
(`z80_read8(z, 0x006E)`), so a legitimate patch is picked up, while the opcode
byte itself remains baked and guarded.  The translator validates the database
against the analysis, so an unlisted write or a stale entry fails the build.

What the platform must not do: write the image again after `z80_image_loaded`,
or bypass `z80_code_write`.  A 68000-side rewrite of the same bytes would trap,
which is deliberate: the translated code is only valid for the exact image.

## 8. Runtime interface for the platform

`src/platform/z80.h` declares what the platform implements:

```c
uint8_t z80_read8(struct z80 *z, uint16_t addr);
void    z80_write8(struct z80 *z, uint16_t addr, uint8_t value);
uint8_t z80_in(struct z80 *z, uint16_t port);
void    z80_out(struct z80 *z, uint16_t port, uint8_t value);
uint8_t z80_int_ack(struct z80 *z);      /* IM 2 vector byte */
```

- `z80_write8` must call `z80_code_write(z, addr)` before storing.
- The memory map is the platform's: the driver expects the 8 KiB RAM at
  `0x0000-0x1FFF`, the YM at `0x4000-0x4003`, the bank register at `0x6000`,
  the PSG at `0x7F11` and the banked ROM window at `0x8000-0xFFFF`.  The tests
  use a flat 64 KiB RAM and a port function that returns `port & 0xFF`.
- `z80_int_ack` is only called for IM 2; the driver uses neither IM 1 nor IM 2.

The runtime also provides `z80_reset`, `z80_image_loaded`, `z80_code_write`,
`z80_run`, `z80_irq`, `z80_nmi` and `z80_trap`.  `z80_trap` prints
`TRAP z80 pc=XXXX: reason` on stderr and exits with status 3.

The platform's start-up order is:

```c
z80_reset(&z80);
z80.image = &z80_driver_image;   /* the generated descriptor */
/* the 68000 loader copies the image into the platform's Z80 RAM */
z80_image_loaded(&z80);          /* verifies, sets z80.run */
z80_run(&z80, 488);              /* per scanline, interleaved with the 68000 */
```

`g_z80` is the single instance, like `g_cpu` for the 68000.

## 9. Single-instruction test mode

For a future differential test against a reference Z80 core:

```
python3 tools/z80/translate.py --one '36 12' --at 1000 --name z80_one_demo --out demo.c
```

decodes exactly the given bytes as one instruction at `--at` (default
`0x1000`) and emits:

```c
void z80_one_demo(struct z80 *z);
```

The function's entry switch expects `z->pc == 0x1000`; it executes that one
instruction and leaves `z->pc` at the next address (or at the transfer target
for a jump/call/return/RST).  It charges the documented T-states and does not
check a budget or dispatch to the target, so the harness can compare the whole
`struct z80` and memory with a reference after one instruction.  Block
instructions execute one iteration; the repeat is a control-flow back-edge, not
part of a single instruction.  Every documented encoding can be emitted this
way; `--coverage` generates all 716 of them and `check-z80` compiles the file.

## 10. Checks

`./dev check-z80` runs, in order:

1. the 260-entry decoder table and the 27 refused encodings;
2. the loader verification (the six 68000 instructions and the sums);
3. the analysis of the real image: 360 instructions, 732 code bytes, 4991 data
   bytes, no unreached byte, every indirect transfer resolved or listed;
4. generation of `build/gen/z80/z80_driver.c` and compilation with
   `-Wall -Wextra -Werror -O2`;
5. generation and compilation of all 716 documented encodings, plus a
   runtime check that one generated `--one` function executes exactly one
   instruction (stores the operand, leaves `pc` at the next address and
   charges 10 T);
6. 47 hand-assembled programs: arithmetic and flags, 16-bit arithmetic,
   rotates/shifts, bit operations, `ldir`/`lddr`/`cpir` (including a carry-in
   case), stack, calls and returns, conditional jumps, `djnz`, index
   registers, `ex`/`exx`, `daa`, `neg`, `cpl`/`scf`/`ccf`, IM 1 interrupts,
   NMI and RETN, halt, halt idle and halt wake, `di`/`ei`, I/O,
   `ld a,i`/`ld a,r`/`ld r,a`, RRD/RLD, and a mixed program;
7. the resume test: the mixed program is split at every instruction boundary
   (31 boundaries, 30 splits) and each resumed run must end with the same state
   and the same total T-states as the uninterrupted run;
8. the guard: a write to a code byte traps, a write to a mutable operand is
   accepted, a write to the data area is accepted, and a corrupted image traps
   at load;
9. a real-driver smoke run: from reset the translated driver clears the mailbox
   and reaches the `0x1FFE` wait loop; with a kick byte it runs the work loop,
   writes `0x2B`/`0x00` to the YM latch and returns to the wait loop.

The last line is `PASS: check-z80 decode=... programs=... coverage=716
instructions=360 code=732 data=4991 selfmod=28 resume=31`.

## 11. What is unverified

Everything about flags and timing is **by documentation** until the
differential test exists.  Specifically:

- The F3/F5 choices in section 5, the CP operand rule, the BIT value rule and
  the block-instruction flag formulas are documented-by-test behaviour as
  understood from public Z80 documentation, not compared against a reference
  core in this tree.  The WZ/MEMPTR register is not modelled, so
  `BIT b,(HL)`/`BIT b,(IX+d)` F3/F5 are the byte's bits, not the address high
  byte's; a reference core may differ.  The Q flag is not modelled.
- The T-state table is from the manual; the taken/not-taken and block repeat
  extras are not yet compared with a reference.  The DAC sample rate depends on
  this table, so the later sound task must validate the loop timing.
- R is incremented per M1 fetch; HALT's idle fetch increments are not modelled.
- IM 0 delivery traps because it would require executing an opcode from the
  data bus.  The driver never uses it.
- The bank/YM/mailbox attribution is constant propagation over the paths the
  analysis found.  The driver has no indirect transfers, so the code coverage
  is complete; the values written are not checked here (the platform and the
  differential test will do that).
- The driver's `0x1FFF` busy-flag protocol and the 68000 side of the mailbox
  are described in `db/z80/notes.md` but not exercised end-to-end here; the
  platform task owns that.

## 12. Open questions

1. Does the platform's Z80 RAM write path (the 68000 side) go through
   `z80_code_write` for every write, including the loader?  It must, or the
   guard has a hole.  The loader window is safe because `image_ok` is false
   until `z80_image_loaded`.
2. The 68000 writes the YM directly and the Z80 writes it too; the shared
   latches and the busy bit need one model.  The Z80's own traffic is the
   `0x2B`/DAC init and the busy-wait handshake; the exact interleaving with the
   68000's register writes is a platform question.
3. The two command slots A and B and the bank-byte semantics of a record are
   only partly decoded (`db/z80/notes.md`); the Z80 side treats them as opaque
   bytes.
4. What the reference core does with `BIT b,(HL)` F3/F5 and with the block
   instruction flags is the first thing the differential test should print.
5. The NMI vector: `0x0066` is valid translated code but not a handler.  If the
   platform ever raises NMI, it will run the streaming routine at that point;
   the driver never enables interrupts, so this is not expected.
