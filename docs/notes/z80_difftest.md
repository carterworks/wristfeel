# Z80 differential test

`oracle/z80difftest/` compares every documented Z80 instruction the translator
emits against the reference Z80 core wrapped in `oracle/z80/`.  It is the Z80
counterpart of `oracle/difftest/`: one complete processor state and one
instruction, then a field-by-field comparison.

The first run reports **31,572 failing cases out of 425,003** for seed 1 and 500
states per encoding.  Every failure is classified and explained below; the
summary is in section 5 and the example values are in section 6.  The harness
itself and its planted-error self-test pass.

## 1. How to run

```
./dev z80-difftest                         # all groups, inherited SEED, STATES=500
./dev z80-difftest SEED=1                  # the reproducible run in this note
./dev z80-difftest SEED=7 STATES=200       # another reproducible run
./dev z80-difftest GROUP=main STATES=50    # main | cb | ed | dd | fd | ddcb | fdcb | driver | all
./dev z80-difftest GROUP=ed SEED=3         # one prefix group
./dev check-z80-difftest-selftest          # planted-error self-test
```

`STATES` defaults to 500.  `GROUP` accepts a comma-separated list
(`GROUP=main,ed`).  The binary itself defaults to seed 1, but the repository's
`mk/hand.mk` sets `SEED ?= 20261209`, so a bare `./dev z80-difftest` inherits
20261209; pass `SEED=1` for the exact numbers below.  The failure classes are
identical for both seeds; only the per-case counts move slightly.

The run prints the seed, the quirk table, one line per failing encoding, a
per-group line, the interrupt scenarios, the driver-instruction line, a summary
by group, a summary by mnemonic class, the run time, and finally

```
PASS: z80-difftest encodings=<n> cases=<n> failed=0
FAIL: z80-difftest encodings=<n> cases=<n> failed=<n> (<kinds>: register=.. documented_flag=.. undocumented_flag=.. memory=.. tstates=.. control=..)
```

The full report is standard output.  One fully printed minimal example per
failing encoding is written to `build/z80difftest/failures.txt`; it contains
the bytes, mnemonic, state before, both result states, both access sequences and
the difference detail.  The seed and state index in the example reproduce it.

## 2. What is generated

The generator imports the translator's own decoder, emitter and analysis:

- all documented encodings of the seven groups are enumerated from
  `tools/z80/decode.py` exactly as `translate.py --coverage` does:
  main 252, CB 248, ED 76, DD 39, FD 39, DDCB 31, FDCB 31 = **716**;
- 176 of them have operand bytes (immediates, displacements or addresses) and
  get four operand variants: all-zero, all-`0xFF`, and two deterministic random
  ones (1,244 single-instruction functions in total);
- the 360 instructions of the real driver are decoded from the analysis API;
  their distinct exact byte encodings are run as a separate `driver` group
  (**134** distinct encodings), so the driver's real immediates, displacements
  and jump targets are exercised even when they are not one of the four random
  variants;
- every function is the translator's `--one` mode emitted at `0x1000`, one C
  file per prefix group, compiled in one batch.

For each encoding, `STATES` random complete states are generated.  A state
contains A/F/B/C/D/E/H/L, the whole shadow set, IX, IY, SP, PC, I, the
architectural R value, IFF1/IFF2, IM, WZ (oracle only), and memory filled with
deterministic random bytes around HL, BC, DE, SP-2..SP+1, IX, IX+d, IY, IY+d
and the instruction's immediate address.  The instruction bytes are always at
`0x1000`.  Each state picks one of the encoding's operand variants round-robin,
so an operand encoding gets `STATES/4` states per fragment.

Compared: A, F (all eight bits), B, C, D, E, H, L, all shadows, IX, IY, SP, PC,
I, R (normalised as described below), IFF1, IFF2, IM, halted, the EI delay,
the return T-states, data reads and writes in order (address, value, order),
port reads and writes, and the final memory effects implied by the access log.
Register values alone are also checked as `register`; a PC difference is
`control`; a T-state difference is `tstates`; an access difference is `memory`.

## 3. Quirks applied explicitly

The table is printed by the harness at the start of every run.  Each quirk is
applied at exactly one place; nothing else is loosened.

| id | quirk | why |
|---|---|---|
| Q1 | `INI`/`IND`/`INIR`/`INDR` oracle cost is reduced by 4 T before comparison | the core charges an extra I/O-read cycle; documented Z80 is 16/21, the core is 20/25.  This is the documented `DISAGREE` of `check-z80-oracle`. |
| Q2 | For the unprefixed `HALT` encoding the oracle PC is increased by 1 | the core leaves PC on the HALT opcode (0x1000); the translator's test mode leaves it at the next address (0x1001). |
| Q3 | R is compared as `(oracle.r & 0x7F) \| oracle.r2`, and the translated R is seeded with the same value | the core keeps the 8-bit refresh counter in `r` and bit 7 in `r2`; the translator keeps one 8-bit value with a frozen bit 7.  Idle HALT fetches increment the core's R but not the translator's; R is therefore not compared across halt idle time. |
| Q4 | WZ is randomised and never compared | the translator does not model MEMPTR.  `BIT b,(HL)` and `BIT b,(IX+d)` F3/F5 depend on WZ in the core, so those bits are expected to disagree.  This is the first item of "what is unverified" in `docs/z80_translator.md`. |
| Q5 | `after_ei` is compared with `ei_delay` for the emitted instruction only | the one-instruction test mode has no following instruction boundary.  The EI-delay, mode-1 and HALT scenarios drive `z80_run` so the runtime boundary is tested separately. |
| Q6 | For a repeating block instruction whose oracle cost is 21 T (adjusted for Q1), the harness subtracts the 5 T repeat back-edge and normalises the oracle PC to the next instruction | the one-instruction test mode executes one iteration and stops before the repeat back-edge (`docs/z80_translator.md` section 9).  Termination (16 T) is compared directly.  Both forms are exercised by the random BC/B states. |

## 4. Interrupt scenarios

Three scenarios drive the translated runtime (`src/platform/z80_rt.c` linked
into the test only) and the oracle to the same boundaries:

| scenario | checks |
|---|---|
| `ei_delay_blocks_irq` | EI executes, the following NOP still executes, the IRQ is accepted at the next boundary: 4+4+13 = 21 T, pushed return address `0x1002`, IFF1/IFF2 cleared, PC `0x0038`. |
| `mode1_accept` | with IFF1 set and no EI delay the next step is the interrupt: 13 T, the current PC `0x1000` is pushed, both IFF bits clear, PC `0x0038`, no instruction executes. |
| `halt_wakeup` | HALT sets halted and costs 4 T; 8 T of idle add 8 T; an IRQ then pushes `0x1001`, costs 13 T, clears halted/IFF, and jumps to `0x0038` (4+8+13 = 25 T). |

All three pass on the reported run.

## 5. Result: seed 1, 500 states

```
group main:   encodings=252 cases=126000 failed=9418
group cb:     encodings=248 cases=124000 failed=2999
group ed:     encodings=76  cases=38000  failed=9041
group dd:     encodings=39  cases=19500  failed=500
group fd:     encodings=39  cases=19500  failed=500
group ddcb:   encodings=31  cases=15500  failed=3008
group fdcb:   encodings=31  cases=15500  failed=3001
group driver: encodings=134 cases=67000  failed=3105
interrupt tests: 3 passed
driver instructions: 134 distinct encodings, failed 7
```

With kind counts:

| group | encodings | cases | failed | register | documented_flag | undocumented_flag | memory | tstates | control |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| main | 252 | 126000 | 9418 | 0 | 482 | 452 | 8484 | 0 | 0 |
| cb | 248 | 124000 | 2999 | 0 | 0 | 2999 | 0 | 0 | 0 |
| ed | 76 | 38000 | 9041 | 0 | 1994 | 1992 | 2000 | 0 | 4000 |
| dd | 39 | 19500 | 500 | 0 | 0 | 0 | 500 | 0 | 0 |
| fd | 39 | 19500 | 500 | 0 | 0 | 0 | 500 | 0 | 0 |
| ddcb | 31 | 15500 | 3008 | 0 | 0 | 3008 | 0 | 0 | 0 |
| fdcb | 31 | 15500 | 3001 | 0 | 0 | 3001 | 0 | 0 | 0 |
| driver | 134 | 67000 | 3105 | 0 | 0 | 605 | 2500 | 0 | 0 |
| **total** | **850** | **425003** | **31572** | **0** | **2476** | **12057** | **13984** | **0** | **4000** |

`850` = the 716 documented encodings plus the 134 distinct driver byte
sequences.  `425003` = 716×500 documented cases + 134×500 driver cases + 3
interrupt scenarios.

All failures, by mnemonic class (classes not listed had zero failures):

| group | class | encodings | cases | failed | register | documented_flag | undocumented_flag | memory | tstates | control |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| main | scf | 1 | 500 | 233 | 0 | 0 | 233 | 0 | 0 | 0 |
| main | ccf | 1 | 500 | 206 | 0 | 0 | 206 | 0 | 0 | 0 |
| main | call | 9 | 4500 | 2484 | 0 | 0 | 0 | 2484 | 0 | 0 |
| main | push | 4 | 2000 | 2000 | 0 | 0 | 0 | 2000 | 0 | 0 |
| main | rst | 8 | 4000 | 4000 | 0 | 0 | 0 | 4000 | 0 | 0 |
| main | in | 1 | 500 | 495 | 0 | 482 | 13 | 0 | 0 | 0 |
| cb | bit | 64 | 32000 | 2999 | 0 | 0 | 2999 | 0 | 0 | 0 |
| ed | sbc16 | 4 | 2000 | 8 | 0 | 8 | 0 | 0 | 0 | 0 |
| ed | ld16_mem | 8 | 4000 | 4000 | 0 | 0 | 0 | 0 | 0 | 4000 |
| ed | adc16 | 4 | 2000 | 6 | 0 | 6 | 0 | 0 | 0 | 0 |
| ed | ldi | 1 | 500 | 237 | 0 | 0 | 237 | 0 | 0 | 0 |
| ed | cpi | 1 | 500 | 243 | 0 | 0 | 243 | 0 | 0 | 0 |
| ed | ini | 1 | 500 | 247 | 0 | 247 | 0 | 0 | 0 | 0 |
| ed | outi | 1 | 500 | 500 | 0 | 254 | 0 | 500 | 0 | 0 |
| ed | ldd | 1 | 500 | 269 | 0 | 0 | 269 | 0 | 0 | 0 |
| ed | cpd | 1 | 500 | 251 | 0 | 0 | 251 | 0 | 0 | 0 |
| ed | ind | 1 | 500 | 274 | 0 | 274 | 0 | 0 | 0 | 0 |
| ed | outd | 1 | 500 | 500 | 0 | 218 | 0 | 500 | 0 | 0 |
| ed | ldir | 1 | 500 | 254 | 0 | 0 | 254 | 0 | 0 | 0 |
| ed | cpir | 1 | 500 | 248 | 0 | 0 | 248 | 0 | 0 | 0 |
| ed | inir | 1 | 500 | 259 | 0 | 259 | 0 | 0 | 0 | 0 |
| ed | otir | 1 | 500 | 500 | 0 | 235 | 0 | 500 | 0 | 0 |
| ed | lddr | 1 | 500 | 236 | 0 | 0 | 236 | 0 | 0 | 0 |
| ed | cpdr | 1 | 500 | 254 | 0 | 0 | 254 | 0 | 0 | 0 |
| ed | indr | 1 | 500 | 255 | 0 | 255 | 0 | 0 | 0 | 0 |
| ed | otdr | 1 | 500 | 500 | 0 | 238 | 0 | 500 | 0 | 0 |
| dd | push | 1 | 500 | 500 | 0 | 0 | 0 | 500 | 0 | 0 |
| fd | push | 1 | 500 | 500 | 0 | 0 | 0 | 500 | 0 | 0 |
| ddcb | bit | 8 | 4000 | 3008 | 0 | 0 | 3008 | 0 | 0 | 0 |
| fdcb | bit | 8 | 4000 | 3001 | 0 | 0 | 3001 | 0 | 0 | 0 |
| driver | ldir | 1 | 500 | 241 | 0 | 0 | 241 | 0 | 0 | 0 |
| driver | call | 5 | 2500 | 2500 | 0 | 0 | 0 | 2500 | 0 | 0 |
| driver | bit | 1 | 500 | 364 | 0 | 0 | 364 | 0 | 0 | 0 |

The final line of the run is

```
FAIL: z80-difftest encodings=716 cases=425003 failed=31572 (documented_flag+undocumented_flag+memory+control: register=0 documented_flag=2476 undocumented_flag=12057 memory=13984 tstates=0 control=4000)
```

Run time on this machine: 1.5 s of harness time (about 4 s wall including the
build check).  The batching is one generated C file per prefix group; the whole
tree is compiled with `-j2` or lower.

The driver line is **`driver instructions: 134 distinct encodings, failed 7`**.
The seven are `ldir`, `bit 7,(hl)` and the five `call` sites.  The `ldir` and
`bit` failures are only undocumented F3/F5; the `call` failures are only the
16-bit store log order.  No driver instruction fails a register, documented
flag, T-state, control-flow or RAM content comparison, so the driver's
functional path is unaffected by the seven reports.

## 6. Failure classes

Every class below is a statement of what the documentation says, what the
reference core does, and what the translated code does.  Values are from
`build/z80difftest/failures.txt` for seed 1.  Percentages are over 500 states.

### 6.1 `SCF` and `CCF`: undocumented F3/F5

- Documented: SCF/CCF preserve S, Z and P/V, clear H and N, set/invert C, and on
  the ZiLOG NMOS model form X/Y as `(old F | A) & 0x28`.
- Core: `SCF` with A=0x15, F=0x39 gives F=0x29 (X and Y come from the old
  flags as well as A).
- Translated: X/Y are `A & 0x28` only, so the same case gives F=0x01, losing
  both undocumented bits.  `CCF` has the same cause: A=0x20, F=0x1C gives
  core F=0x2D but translated F=0x25 (X missing).
- Cases: `scf` 233, `ccf` 206.

### 6.2 `BIT b,(HL)`, `BIT b,(IX+d)`, `BIT b,(IY+d)`: undocumented F3/F5

- Documented: for `BIT b,r` X/Y come from the tested value; for `BIT b,(HL)`
  they come from the high byte of WZ; for `BIT b,(IX+d)`/`(IY+d)` they come
  from the high byte of the effective address.
- Core: `BIT 0,(IX+0)` with IX=0x542C and byte 0xBB at 0x542C sets F=0x10
  (H only; effective address high byte 0x54 has X/Y clear).
- Translated: X/Y are the tested byte's bits 3 and 5, so F=0x38 (X, Y, H).
  The same happens for `BIT b,(HL)` from the current WZ high byte.
- Cases: 2,999 (CB) + 3,008 (DDCB) + 3,001 (FDCB) = 9,008.  The exact count
  varies because WZ's high byte sometimes happens to match the tested byte.
- The translator does not model WZ (Q4).  `BIT 7,(HL)` is the only BIT in the
  driver; its Z result is correct, only F3/F5 differ.

### 6.3 `IN A,(n)`: documented flags are changed

- Documented: `IN A,(n)` loads A and leaves F completely unchanged.  Only
  `IN r,(C)` updates S/Z/X/Y/PV (and preserves C).
- Core: before F=0x0E, A=0xC1, `IN A,(0x00)` gives A=0x00 and F=0x0E.
- Translated: it uses the `IN r,(C)` flag helper, so the same case gives
  F=0x44 (S/Z/P from the input byte, C preserved), losing the old flags.
- Cases: 495 (482 differ in a documented bit, 13 only in bits 3/5).

### 6.4 `PUSH`/`CALL`/`RST`: 16-bit store order in the access log

- Documented: a push writes two bytes; the Z80 bus order is the high byte at
  SP-1, then the low byte at SP-2.  The final memory is low at the lower
  address.
- Core: the wrapper logs the same two stores in ascending address order: low at
  the final SP, then high at SP+1.  `PUSH BC` with B=0x66, C=0xC6, SP=0xA890
  logs `W A88E=C6`, `W A88F=66`.
- Translated: it performs the hardware order: `W A88F=66`, `W A88E=C6`.
  The address/value multiset is identical and the final 64 KiB is identical;
  only the log order differs.  The harness marks these lines
  `[same address/value multiset, different order]`.
- Cases: 11,984 (main push/call/rst, DD/FD push, the driver's five calls).
  This is the only reason the five driver calls are reported.
- This is a representation difference, not an architectural one.  It is not
  normalised because the task compares write order; a translator that wants
  byte-identical logs would have to emit the low store first.

### 6.5 `OUTI`/`OUTD`/`OTIR`/`OTDR`: port address uses pre-decrement BC

- Documented: the block output instructions write the byte at (HL) to port BC,
  then decrement B and adjust HL.
- Core: the logged port is `((B-1) << 8) | C`, i.e. after the B decrement.
  `OUTI` with BC=0xEC62 logs port 0xEB62.
- Translated: it logs port `BC` before the decrement, 0xEC62.
- Cases: 2,000.  The driver has no `IN`/`OUT` instruction, so this does not
  affect the sound program today.  If I/O is added, use the core's convention
  for the oracle comparison.

### 6.6 `INI`/`IND`/`INIR`/`INDR`/`OUTI`/`OUTD`/`OTIR`/`OTDR`: N flag from the wrong bit

- Documented: N is bit 7 of the transferred byte.
- Core: `INI` reading 0xF8 sets N (F=0x17); `OUTI` writing 0x46 clears N
  (F=0xBD).
- Translated: N is `value & 0x02` (bit 1), so `INI` reading 0xF8 clears N
  (F=0x15) and `OUTI` writing 0x46 sets N (F=0xBF).  The rest of the block-I/O
  flags (S/Z/X/Y from B, H/C carry, P/V parity) match.
- Cases: 1,980 documented-flag cases across the eight encodings.

### 6.7 `LDI`/`LDD`/`LDIR`/`LDDR` and `CPI`/`CPD`/`CPIR`/`CPDR`: Y flag from bit 5 instead of bit 1

- Documented: LDI/LDD form X from bit 3 and Y from bit 1 of
  `A + transferred byte`.  CPI/CPD form X/Y the same way from the adjusted
  subtraction result.  H, N, S, Z, C, P/V are not involved in this class.
- Core: `LDI` with A=0x14 and transferred byte 0x7B: sum 0x8F has bit 1 = 1,
  bit 5 = 0, so the core sets Y: F=0x6D.  `CPD` with A=0x63, byte 0xEE,
  adjusted result 0x74 has bit 1 = 0, bit 5 = 1, so the core clears Y: F=0x16.
- Translated: Y is bit 5 of the same sum/difference, so the two cases come out
  as F=0x4D (Y clear) and F=0x36 (Y set).
- Cases: 1,992 across the eight block move/compare encodings.  This includes
  `LDIR`, the only block instruction in the driver.

### 6.8 `ADC HL,rr` and `SBC HL,rr`: Z flag from the high byte only

- Documented: Z is set when the full 16-bit result is zero.
- Core: `SBC HL,BC` with HL=0x0180, BC=0x00FB, C=0 gives HL=0x0085 and
  F=0x02 (N only, Z clear).
- Translated: it applies the 8-bit S/Z helper to the high byte of the result;
  high byte 0 sets Z, so the same case gives F=0x42 (Z and N).
- Cases: 14.  This only shows up when the high byte is zero and the low byte is
  not; S, H, P/V and C match.

### 6.9 `ED 43/4B/53/5B/63/6B/73/7B`: instruction length 3 instead of 4

- Documented: `LD (nn),rr` and `LD rr,(nn)` are four bytes: prefix, opcode, low,
  high.
- Core: `ED 43 00 00` finishes at PC 0x1004.
- Translated: the decoder reports length 3 for these eight forms, so the
  one-instruction test mode sets PC=0x1003.  The immediate itself is read from
  bytes 2/3 correctly and all memory reads/writes match; only the next PC is
  wrong.  The real driver uses no ED load, so there is no current sound impact,
  but `--coverage` is not actually executing the documented instruction.
- Cases: 4,000.  This is the only control-flow class.

## 7. Self-test

`./dev check-z80-difftest-selftest` generates three wrong copies of real
translator output under `build/z80difftest/selftest/`, links them instead of
the normal tables, and requires the harness to report each one:

```
states: 64
FAIL encoding selftest_wrong_carry mnemonic="add a,a with the carry cleared" cases=64 failed=38 kinds=documented_flag
FAIL encoding selftest_one_tstate_off mnemonic="nop costing 5 T" cases=64 failed=64 kinds=tstates
FAIL encoding selftest_missing_memory_write mnemonic="ld (hl),a without the store" cases=64 failed=64 kinds=memory
group selftest: encodings=3 cases=192 failed=166
FAIL: z80-difftest encodings=3 cases=192 failed=166 (documented_flag+memory+tstates: ...)
PASS: check-z80-difftest-selftest
```

The three plants cover a documented flag, a T-state and a memory write.  The
self-test also shows the harness is not silently passing everything: the three
are detected as three distinct failure kinds, and the normal run's failures are
therefore real comparisons.

## 8. Latent issues found while generating

These do not show up in this driver but are wrong for future work:

- `decode()` on a DD/FD form reads the displacement byte before it checks
  whether the form has one, so a two-byte DD/FD instruction needs a 4-byte
  buffer even though its length is 2.  The real image always has following
  bytes, so translation is unaffected; the generator pads to 4.
- `operand_byte_offsets()` returns main-table offsets for all `ld16_mem` and
  `ld_mem_a` forms.  ED `LD (nn),rr` has its address at bytes 2/3, not 1/2, and
  `LD (BC),A`/`LD (DE),A` have no operand bytes at all.  This only matters if
  such an instruction is ever self-modified.  The generator derives operand
  positions from the prefix group instead, so the difftest covers the correct
  bytes.

## 9. What is not covered

- WZ/MEMPTR is not modelled or compared (Q4); this is the root of class 6.2.
- The Q flag and the SCF/CCF latch variants of other Z80 manufacturers are not
  modelled; the oracle is fixed to ZiLOG NMOS.
- Banked memory, the YM2612/PSG and the driver's self-modifying operands are
  platform/whole-program concerns; this test runs one instruction with a flat
  64 KiB memory.
- NMI delivery, IM 0 and IM 2 are not exercised.  The driver has no `EI` and
  no `IM`, and IM 0 would need an opcode from the data bus.
- The test mode has no instruction boundary of its own, so EI-delay and HALT
  idle behaviour are tested through the runtime scenarios in section 4, not by
  the per-encoding comparison.

## 10. Files

| path | role |
|---|---|
| `oracle/z80difftest/gen.py` | enumerates the 716 encodings, emits the per-group C files, the driver table and `tables.c` |
| `oracle/z80difftest/main.c` | harness: state generation, oracle step, native call, comparison, quirk table, reports, interrupt scenarios |
| `oracle/z80difftest/selftest.py` | builds the three planted-error functions and the self-test tables |
| `oracle/z80difftest/z80difftest.h` | shared case/group metadata |
| `oracle/z80difftest.mk` | `z80-difftest` and `check-z80-difftest-selftest` |
| `build/z80difftest/gen/` | generated group sources (build product) |
| `build/z80difftest/failures.txt` | one full example per failing encoding (build product) |
| `build/z80difftest/selftest/` | planted-error copies and tables (build product) |
