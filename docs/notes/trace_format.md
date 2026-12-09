# Trace record format (rig and game)

Specification of the per-instruction traces written by `--trace-dump` and
`--trace-hash`, in the default mode and in `--trace-cycles` mode, and of the
time field the rig adds with `--trace-cycles` and the game must add next.
Everything here was measured on `build/oracle/rig` built from
`oracle/rig/main.c`; the values below are real output.

## 1. Commands

```
./dev trace-compare MOVIE=idle FRAMES=3                    # default, no time
./dev trace-compare MOVIE=idle FRAMES=3 TRACE_CYCLES=1     # time included
./dev check-trace-compare                                  # self-test of the comparison
```

`TRACE_CYCLES=1` makes `oracle/trace.mk` pass `--trace-cycles` to the rig, to the
game and to `tools/trace_compare.py`; any other value (or none) leaves every
command line as it was.

Rig alone:

```
build/oracle/rig --cycles build/oracle/musashi_cycles.bin --rom rom/ristar.md \
  --movie movies/idle.txt --frames 3 --trace-dump /tmp/rig.dump \
  --trace-from 0 --trace-count 5 --trace-cycles
```

Game alone (once it implements the option):

```
build/ristar-trace --rom rom/ristar.md --movie movies/idle.txt --frames 3 \
  --trace-dump /tmp/game.dump --trace-from 0 --trace-count 5 --trace-cycles
```

Both programs already take `--trace-hash FILE`, `--trace-dump FILE`,
`--trace-from N`, `--trace-count N`. `--trace-cycles` is a flag with no value
and only changes the dump lines and the hash (sections 2-4); the run itself is
not affected.

## 2. Dump records

Text, LF line endings, ASCII, one record per line, fields separated by exactly
one space, no trailing space, no header, no footer. A record is written for
every traced instruction, in execution order, and the registers are the values
**before** the instruction executes (the hook runs before the instruction, so
`pc` is the address that is about to run and the registers are its inputs).

Fields in order:

| # | field | C format | width | base | notes |
|---|-------|----------|-------|------|-------|
| 1 | index | `%llu` | none, variable | decimal | 0 for the first instruction after reset, +1 per traced instruction |
| 2 | pc | `%06X` | exactly 6 | hex, uppercase | 24-bit address |
| 3 | sr | `%04X` | exactly 4 | hex, uppercase | full 68000 status register |
| 4-11 | d0..d7 | `%08X` | exactly 8 each | hex, uppercase | |
| 12-19 | a0..a7 | `%08X` | exactly 8 each | hex, uppercase | |
| 20 | cycles | `%llu` | none, variable | decimal | **only with `--trace-cycles`**: platform master clocks, see section 3 |

19 fields by default, 20 with `--trace-cycles`. There is no binary form: the
dump is a text dump only. `index` is not the same as the dump position: it
counts from the start of the run, so `--trace-from N --trace-count M` writes
the records with `index` N .. N+M-1 (only those that are actually reached).

First five records of the rig, `MOVIE=idle FRAMES=3 --trace-cycles`:

```
0 000206 2704 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00FFFE00 784462
1 00020C 2704 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00FFFE00 784602
2 00020E 2704 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00FFFE00 784658
3 000214 2704 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00FFFE00 784770
4 000216 2704 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00FFFE00 784826
```

Without `--trace-cycles` the same records end after the `00FFFE00` field. The
default mode is byte-for-byte what it was before the option existed.

## 3. Time field (`--trace-cycles`)

Value: the platform clock `c->cycles` (`g_cpu.cycles` in the rig) at the moment
the record is written, i.e. at the start of the instruction, before the
instruction's own cost is charged. It is the same "now" the platform layer uses
for the instruction's bus accesses (`hw_sync`, `vdp_io.c`, `io.c` all compare or
add to it). Unit: **master clocks**, 7 master clocks per 68000 CPU cycle
(`MCLK_PER_CPU_CYCLE`).

What the value contains:

- the reset offset: the rig starts at master clock 784462 (measured;
  `RESET_START_MCLK` rounded to a CPU cycle plus the 40-cycle reset exception in
  `src/platform/sched.c`), so its first record carries 784462. The game runs the
  same platform reset code, so its first record must carry the same value - that
  is the first thing to check in a game trace;
- the cost of every earlier instruction, as charged to the platform clock;
- interrupt entry costs, charged before the handler's first instruction
  (section 5);
- platform charges made by the bus layer during earlier instructions, e.g.
  14 master clocks (2 CPU cycles) per DRAM refresh, about once every 900 master
  clocks, 7 master clocks per Z80 bus access, and the VDP hold charges;
- the frame rebasing described below.

What it does **not** contain: the cost of the instruction it is attached to.
Therefore the delta between two consecutive records is
`cost(earlier instruction) + platform charges that landed in between`, not the
bare opcode cost. Example from the rig: two `rts` (4E75, 16 CPU cycles = 112)
records 112 apart, but others are 126 apart because one 14-clock refresh charge
landed between them.

Frame rebasing: `src/platform/sched.c` subtracts one frame of master clocks
(`FRAME_MCLK` = 3420 x 262 = 896040) from the clock at every frame end. The
time field is therefore **not monotonic**: once per frame it drops back to a
small value. Measured drops in a 3-frame rig run (consecutive records):

```
idx 2199094 pc 0048FC t=895832 -> idx 2199095 pc 0048FE t=919
idx 2201737 pc 0048F8 t=895832 -> idx 2201738 pc 0048F8 t=919
idx 2260092 pc 0C97DE t=895994 -> idx 2260093 pc 0C97DE t=24
```

The exact size of the drop is `896040 - cost(last instruction of the frame)`
plus platform charges, so it is around -895000 to -896000 master clocks. For
comparison: identical runs rebase at the same instruction, so the raw values
match; a run whose frame boundary lands at a different instruction shows a
difference in the time field at exactly that point (and, usually, a changed
instruction stream soon after).

## 4. Hash file (`--trace-hash`)

Text, LF line endings, plain decimal/hex tokens like the dump, one line per
completed chunk of 65536 traced instructions and a final end line:

```
<chunk index> <hash>
...
end <instruction count> <hash>
```

- chunk index: decimal, 0-based, `index / 65536 - 1` at the moment the chunk
  completes;
- hash: exactly 16 lowercase hex digits, FNV-1a 64-bit (offset basis
  `0xcbf29ce484222325`, prime `0x100000001b3`, byte-wise `hash ^= byte; hash *= prime`
  in 64-bit arithmetic);
- bytes fed, in this order: `pc` as four bytes little-endian, `d0`..`d7` as four
  bytes little-endian each, `a0`..`a7` likewise, `sr` as two bytes
  little-endian, and with `--trace-cycles` the time as two more 32-bit values
  little-endian, low half then high half. `index` is never hashed;
- `end` line: decimal total number of traced instructions and the same hash
  formatting.

The hash covers every traced instruction from index 0, independent of whether a
dump window is active. With `--trace-cycles` the time is part of the hash, so a
run whose instructions match but whose timing does not has different chunk
hashes. That is what makes `tools/trace_compare.py` find a time-only difference
at all.

Example (`MOVIE=idle FRAMES=8 --trace-cycles`: 92434 instructions, so one full
chunk and the end line):

```
0 62453bfead8940c7
end 92434 2e3596ce7c2dc4f7
```

The 3-frame run stays under 65536 instructions and has only the end line:
`end 24380 3a36f136e8c81b86`.

## 5. Interrupts

The hook fires before each instruction, after any interrupt check at the top of
the core's execute call. When an interrupt is accepted:

- no record is written for the exception itself;
- the interrupted instruction keeps its normal record (the one already written
  before it ran);
- the handler's first instruction is the next record, with the handler's `sr`
  (interrupt mask set to the accepted level, supervisor set) and the `a7` after
  the 6-byte exception frame;
- the 44-CPU-cycle entry cost (308 master clocks) is charged by the interrupt
  acknowledge callback *before* the handler's first instruction is traced, so
  the handler record's time already includes it.

The rig charges it in `rig_int_ack` (`g_cpu.cycles += 44 * MCLK_PER_CPU_CYCLE`);
the game charges the same 308 in `m68k_irq` before it dispatches the handler.

The idle movie takes its first interrupt during frame 168 (before that the game
keeps `sr` = 2704, i.e. interrupt mask 7, and only lowers the mask briefly). The
three consecutive records around it, straight from the dump
(`FRAMES=170 --trace-cycles`):

```
2269881 004656 2711 0000FFFF 41E0FFFF 000001E0 00000200 00000010 00000000 00000000 0000FFFF 00A01FEA 00A0165B FFFFEA6A 00000000 00000000 00000000 00C00004 00FFFDFC 864269
2269882 0004C6 2711 0000FFFF 41E0FFFF 000001E0 00000200 00000010 00000000 00000000 0000FFFF 00A01FEA 00A0165B FFFFEA6A 00000000 00000000 00000000 00C00004 00FFFE00 864381
2269883 004284 2600 0000FFFF 41E0FFFF 000001E0 00000200 00000010 00000000 00000000 0000FFFF 00A01FEA 00A0165B FFFFEA6A 00000000 00000000 00000000 00C00004 00FFFDFA 864815
```

- 2269881: `rts` at 004656, time 864269.
- 2269882: `move.w #$2500,sr` at 0004C6, time 864381. The 112-clock step from
  864269 is the `rts` cost (16 CPU cycles), so this record starts exactly where
  the previous instruction ended. The write lowers the interrupt mask to 5, the
  pending level-6 interrupt is accepted inside this instruction; its record is
  the last one before the handler.
- 2269883: first handler instruction `tst.b $E5BC` at 004284, time 864815,
  `sr` 2600 (mask 6), `a7` 00FFFDFA (= 00FFFE00 - 6 for the exception frame).
  The PC jump 0004C6 -> 004284 is the level-6 autovector at ROM 000078.

Arithmetic:

```
864381  record of the interrupted instruction (mask-lowering move.w #$2500,sr)
+   112  its cost, 16 CPU cycles x 7
+   308  interrupt entry, 44 CPU cycles x 7, charged in the acknowledge callback
+    14  one DRAM refresh charge that landed at the sync between the two records
= 864815  record of the handler's first instruction
```

Every number in that sum is measured. The second interrupt of the same run has
no platform charge in the window and isolates the 308:

```
2270279 0042E4 ... 00FFFDFA 58295     move.w #$2500,sr, cost 112
2270280 004284 ... 00FFFDF4 58715     first handler instruction, sr 2600
2270281 004288 ... 00FFFDF4 58799     next handler instruction, cost 84 (12 CPC)
```

`58295 + 112 + 308 = 58715`, i.e. the handler's first record carries exactly
44 CPU cycles (308 master clocks) of entry on top of the interrupted
instruction. So when reading a trace: the record before a jump into a vector
target is the instruction during/after which the interrupt was accepted, and the
difference in the time field minus that instruction's cost is the entry cost
(308) plus whatever the platform charged in the same window.

## 6. Frames and sync points

There are no frame markers, no sync-point records and no end-of-run record in
the dump: the trace is purely instructions, and interrupts, frame boundaries and
VDP events are invisible except through the pc/sr/a7 changes and the time field
(in `--trace-cycles` mode). In particular:

- an interrupt shows only as a pc jump to the vector target and the 308-clock
  step described in section 5;
- a frame boundary shows only as the 896040-clock rebase of the time field;
- the hash file carries the total instruction count in its `end` line, which is
  the only "how far did it get" marker.

`--frames N` stops both programs after the same number of frames, so the two
instruction counts in `end` lines should agree; a mismatch means one program
stopped earlier (trap, crash or hang).

## 7. What the game must do for `--trace-cycles`

1. Accept `--trace-cycles` in `run_parse_args`-consumed arguments (the rig
   consumes it in `main`); without the flag the output must stay byte-for-byte
   as today, including the hash.
2. With the flag, append one decimal field to every dump record: the platform
   clock `c->cycles` at the existing trace call site, i.e. at the moment of the
   trace hook, before the current instruction's cost is charged.
3. With the flag, mix that value into the trace hash as low 32 bits then high
   32 bits, both little-endian, immediately after `sr`.
4. Everything else (field order, widths, hash chunking, `end` line) stays as in
   sections 2 and 4.

Then `./dev trace-compare MOVIE=idle FRAMES=3 TRACE_CYCLES=1` either passes with
`trace: identical instructions=24380 (time included)` or reports the first
difference with both times:

```
  differing fields: cycles
  same instruction, different time: rig 700 game 1008, delta +308 master clocks (game - rig)
FAIL: trace-compare first_diff=1 time_delta=+308
```

or, when the instruction itself differs:

```
  differing fields: pc
FAIL: trace-compare first_diff=1
```

While the game does not accept the option, the comparison stops with a single
line: `FAIL: trace-compare game does not accept --trace-cycles ...`.

## 8. Traces under deferral

With a deferral set (section 3 of `docs/notes/verifier_design.md`) the record
stream contains exactly the non-deferred instructions of the run, in order: at
a deferred PC neither the rig nor the game's trace hook writes a record, while
the instruction's cost is still charged and appears in the time field of the
next record. The `index` therefore counts only written records, so a deferred
run has fewer records than the same run without the set and its `end` count is
the number of non-deferred instructions; hash chunk boundaries follow the
filtered stream. The rig reads the set with `--defer FILE`; the game side is
built with the same file into `build/ristar-trace-defer`, and the record format,
hash input order and frame rebasing are unchanged. An empty set is byte-for-byte
the run without the option. A hardware access from a deferred instruction is a
contract violation and aborts the rig with exit code 5 and
`DEFER VIOLATION pc=<pc> address=<address>`, so such a record never appears in a
completed trace.
