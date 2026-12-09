# Lockstep: game against the rig

Target: `idle`, frames 0-600, instruction trace (with times) and all six
frame columns identical between `build/ristar-headless`/`build/ristar-trace`
and `build/oracle/rig`. Times are platform master clocks, the field specified
in `docs/notes/trace_format.md`; `TRACE_CYCLES=1` selects it on both sides.

Before this task the game matched the rig's instruction trace for `idle`
frames 0-2 (24380 instructions) but work RAM differed from frame 168 and VRAM
from frame 215, because interrupts were accepted at a different time.

This log continues through `level1` (3600 frames): rows 0-12 are the idle
work, rows 13-27 are the level-1 lockstep, the frame comparisons and the C
stack measurement.

| # | command | first difference | cause | fix (file/function) | test |
|---|---|---|---|---|---|
| 0 | `check-platform-core` (before the fixes) | unit tests: reset state, R1, R2, G7, G9 fail | G1/G3/G7/G9/G11 not implemented | - | `reset`, `irq-resync-after-handler`, `irq-no-sync-before-first-handler-insn`, `trace-mode-traps`, `unknown-log-opt-in` |
| 1 | `check-platform-core` | - | - | `m68k_sync` loop + `c->pc`; boundary R2 suppression; `m68k_irq_in_insn` R3; trace-mode and reset fixes; opt-in unknown log (`src/platform/m68k_rt.c`) | tests above, `irq-far-event-keeps-cycle-end` |
| 2 | `python3 tests/translate/run_tests.py` | `interrupt accepted by move to sr`: stacked SR/PC read from ROM 0x500 instead of RAM | test used absolute-short 0x0500, which is ROM | test addresses moved to 0xFFFFF500 (`tests/translate/run_tests.py`) | `irq-inside-move-to-sr`, `irq-inside-rte`, `irq-negative-cases` |
| 3 | `python3 tests/translate/run_tests.py` | `handler first instruction` 420 not 392 | `move #imm,sr` costs 16 CPU cycles in the table (`check-cycles` matches Musashi), not the review's 12 | expectation corrected | `irq-inside-move-to-sr` |
| 4 | `difftest FAMILY=all CYCLES=1 ACCESS=1 ODD=1 IMASK=1` | - | G4 extras now go to `pending` for program translation; the harness compares extras only and has no `INSN`, so `TestFlow` keeps charging `c->cycles` | `Ctx.add_cycles`/`Flow.add_extra_cycles` (`tools/m68k/emit.py`) | `movem-extra-cycles-are-pending` |
| 5 | `trace-compare MOVIE=idle FRAMES=3 TRACE_CYCLES=1` | identical, 24380 instructions | - | R1/R2/R3, G5 logical PC, G6 PC at sync, trace pc masked to 24 bits | - |
| 6 | `trace-compare MOVIE=idle FRAMES=30 TRACE_CYCLES=1` | identical, 400446 | - | - | - |
| 7 | `trace-compare MOVIE=idle FRAMES=170 TRACE_CYCLES=1` | identical, 2275760 (includes the first interrupt at frame 168) | - | - | - |
| 8 | `trace-compare MOVIE=idle FRAMES=300 TRACE_CYCLES=1` | identical, 3804187 | - | - | - |
| 9 | `trace-compare MOVIE=idle FRAMES=600 TRACE_CYCLES=1` | identical, 7185565 | - | - | - |
| 10 | `run-headless` + `compare_runs.py` idle, 600 frames | none: fb/ram/vram/cram/vsram/regs 600/600 | - | - | - |
| 11 | `trace-compare MOVIE=idle FRAMES=3000 TRACE_CYCLES=1` | identical, 34126904 | - | - | - |
| 12 | `run-headless` + `compare_runs.py` idle, 3000 frames | none: all six 3000/3000 | - | - | - |
| 13 | `trace-compare MOVIE=level1 FRAMES=3600 TRACE_CYCLES=1` | instruction 9604701 (during frame 799): the level-6 handler entered at 0x4C58 returns, as the rig does, to 0x6C6C; the game traps `pc=004C58: interrupt handler returned to 006C6C instead` | 0x6C6C is inside `fn_004C90` and is not a function entry in the analysis, so `m68k_resume` refuses it; the rig continues at 0x6C6C | none made: the idle 0-600 target was already reached and the task says to report instead of starting another fix. Likely data fix: a `db/entries.txt` line for 006C6C (a handler return target observed in a real run), then `./dev analyze` | - |
| 14 | `run-headless` + `compare_runs.py` level1, 3600 frames | none on frames 0-798: all six 799/799; run stops during frame 799 at the trap above | same as 13 | - | - |
| 15 | `./dev analyze` after adding 006C6C | `PASS: analyze`; functions 5125 -> 5126, instructions 73612 (unchanged), duplicated 10589 -> 10586, code bytes 311266 (unchanged) | 006C6C existed only as a label inside `fn_004C90`; `m68k_resume` can only dispatch function entries | `db/entries.txt`: `006C6C rte return target ...` | data line, no unit test |
| 16 | `trace-compare MOVIE=level1 FRAMES=800 TRACE_CYCLES=1` | `TRAP pc=004C58: interrupt handler returned to 000508 instead`, last common instruction 9604703 | the stub now runs and its `rts` returns to 000508, the main loop continuation after `jsr $006490` at 000504; 000508 is a return address, not an entry | `db/entries.txt`: `000508 rts return target ...` | data line, no unit test |
| 17 | `trace-compare MOVIE=level1 FRAMES=800 TRACE_CYCLES=1` | identical, 9617459 instructions (time included) | - | - | - |
| 18 | `trace-compare MOVIE=level1 FRAMES=1200 TRACE_CYCLES=1` | `UNKNOWN TARGET 004C96 from 006C8E kind j` at instruction 12094350 | the deferred decoder resumes through `jmp (a3)` at 006C8E with a saved PC; the saved PC is an instruction boundary in the RLE decoder, and the observed-target table lacked 004C96 | `db/indirect.txt`: `j 006C8E 004C96` | data line, no unit test |
| 19 | `trace-compare MOVIE=level1 FRAMES=1200 TRACE_CYCLES=1` | `UNKNOWN TARGET 004C5E from 006C8E kind j` at instruction 12728988 | same mechanism, saved PC 004C5E | `db/indirect.txt`: `j 006C8E 004C5E` | data line, no unit test |
| 20 | `trace-compare MOVIE=level1 FRAMES=1200 TRACE_CYCLES=1` | `UNKNOWN TARGET 004C66 from 006C8E kind j` at instruction 13249056 | same mechanism, saved PC 004C66 | `db/indirect.txt`: `j 006C8E 004C66` | data line, no unit test |
| 21 | `trace-compare MOVIE=level1 FRAMES=1200 TRACE_CYCLES=1` | identical, 14250060 instructions (time included) | - | - | - |
| 22 | `trace-compare MOVIE=level1 FRAMES=2000 TRACE_CYCLES=1` | identical, 23472121 instructions (time included) | - | - | - |
| 23 | `trace-compare MOVIE=level1 FRAMES=3600 TRACE_CYCLES=1` | identical, 41484520 instructions (time included) | - | - | - |
| 24 | `run-headless MOVIE=level1 FRAMES=3600` + `compare_runs.py build/rig/level1 build/run/level1` | none: fb/ram/vram/cram/vsram/regs 3600/3600 | - | - | - |
| 25 | `trace-compare MOVIE=idle FRAMES=3000 TRACE_CYCLES=1` and `run-headless MOVIE=idle FRAMES=3000` + compare | identical, 34126904 instructions; all six 3000/3000 | the level-1 fixes did not disturb idle | - | - |
| 26 | `compare_runs.py build/ref/level1 build/run/level1` | fb 2085/3600 first diff 413; ram 209/168; vram 1580/181; cram 3600/3600; vsram 3599/796; regs 3597/168, i.e. exactly the rig-versus-reference numbers | reference emulator and rig differ after frame 413; the game now follows the rig everywhere | - | - |
| 27 | C stack probe, `RISTAR_STACK_LOG`, idle 3000 and level1 3600 | level1: max 37016 bytes, 102 `rte` events at 0042E8 -> 006C6C, +352 bytes each (35904 total), constant 36152 after frame ~1300; idle: max 1096, flat 248 | the level-change handler rewrites its own stacked PC; the abandoned C frames stay alive | `src/platform/m68k_rt.c`, `src/platform/main.c`, `tools/m68k/program.py` (trace build only); see `docs/notes/c_stack_depth.md` | measurements above; trace/frames unchanged |

Notes:

- `m68k_irq` keeps its two-argument shape for the boundary case and the new
  `m68k_irq_in_insn` is the R3 entry, so `oracle/`'s own definitions of the
  runtime hooks (which must not be edited here) keep compiling.
- The G4 split (program extra in `pending`, harness extra in `cycles`) is
  forced by `oracle/difftest/difftest.c:514` (`*charged_clocks =
  test_cpu.cycles;`); editing `oracle/` is outside this task and the strict
  difftest still passes 8700/0.
- The trace dump masks the instruction address to 24 bits, which is what the
  rig writes and what `docs/notes/trace_format.md` specifies; execution still
  uses the logical PC of a RAM segment.

## What 004C58 and 006C6C are

(Row 13's "handler entered at 004C58" means the handler's return address, that
is, the interrupted instruction; the handler itself starts at 004284.)

The level-6 handler starts at 004284. When the byte at FFE5BC has bit 7 set
(a decoder context is already saved), the handler takes a save-and-defer path:
it copies the exception frame's SR and PC to FFE6CC/FFE6CE, copies d0-d3/d6
and a0-a2 to FFE6C2/FFE6B6, replaces the stacked return PC with 006C6C and
then continues its normal work. At the end it clears FFEA08, restores the
registers, lowers the mask to 5 and `rte`s. The game therefore does not resume
the interrupted instruction; it lands on the small stub at 006C6C, which
waits while FFEA08 is nonzero and then `rts`es.

That `rts` pops 000508, which the main loop pushed with `jsr $006490` at
000504, so control returns to the main loop after the frame-step call. The
decoder chunk at 004C58 (and the other entry points in 004C3E-004CA6) is
abandoned; it is resumed later from the saved
PC: 006C60 is the step entry the main loop calls (it copies the step budget
EA0A to EA08); 006C74 restores a0-a2/d0-d3/d6 and a3 = the saved PC, 006C84
sets FFE5BC to FF, 006C8A restores SR and 006C8E jumps through a3. Only three
instructions need quoting:

```
004302  move.l #$6C6C, ($2,a7)
006C70  bne.s  $00006C6C
006C72  rts
```

The handler's rewrite is why the interrupt returns to 006C6C instead of the
interrupted address; the stub's `rts` is why the game continues at 000508;
and the deferred `jmp (a3)` at 006C8E is why 004C5E, 004C66 and 004C96 (and
the rest of the decoder's instruction boundaries) are code entries too.

## Database lines added

`db/entries.txt`:

| line | justification |
|---|---|
| `006C6C rte return target: 004302 overwrites the level-6 handler's stacked PC ...` | observed rig target of the `rte` at 0042E8; also reached by `jmp 006C6C` at 004CA6; without it the first level-1 deferral traps at 006C6C |
| `000508 rts return target: the level-6 handler's wait stub returns here ...` | observed rig target of the `rts` at 006C72; 000508 is the main-loop continuation (`bra` back to 0004EC) after `jsr $006490` at 000504; without it the first level-1 deferral traps at 000508 |

`db/indirect.txt` (all targets of `jmp (a3)` at 006C8E; the 28 targets that
were already there came from the reference edges. These 18 cover the deferred
resume: three were produced by the rig, and the rest are the other instruction
boundaries of the same decoder that the same mechanism can resume):

| line | justification |
|---|---|
| `j 006C8E 004C96` | observed at instruction 12094350, decoder entry after the 004C94 branch |
| `j 006C8E 004C5E` | observed at instruction 12728988, saved PC of a decoder deferral |
| `j 006C8E 004C66` | observed at instruction 13249056, saved PC of a decoder deferral |
| `j 006C8E 004C40 004C42 004C60 004C68 004C6C 004C6E 004C72 004C7A 004C8E 004C92 004C94 004C9E 004CA0 004CA2 004CA6` | the handler saves the *current* PC (0042F0 copies `(2,a7)` to FFE6CE) and 006C8E jumps to it, so while the decoder runs with FFE5BC=FF every instruction boundary in 004C3E-004CA6 can become a resume target; 004C5E/004C66/004C96 prove the mechanism, the remaining boundaries are added for the same reason |

All lines are in the files' sorted order (`tools/db.py check` passes:
`entries=22 edges=300`).

## Final gate

| command | result |
|---|---|
| `./dev test` | `PASS: test 18 checks`; difftest `total: cases=8700 failed=0`; check-translate `unit tests: 32 passed`, `warnings: 0` |
| `./dev check-platform-core` | `PASS: check-platform-core` (21 tests, all `ok`) |
| `./dev trace-compare MOVIE=idle FRAMES=3000 TRACE_CYCLES=1` | `identical instructions=34126904 (time included)`, `PASS: trace-compare` |
| `compare_runs.py build/rig/idle build/run/idle` | `fb/ram/vram/cram/vsram/regs: compared=3000 equal=3000 first_diff=-` |
| `./dev trace-compare MOVIE=level1 FRAMES=3600 TRACE_CYCLES=1` | `identical instructions=41484520 (time included)`, `PASS: trace-compare` |
| `compare_runs.py build/rig/level1 build/run/level1` | `fb/ram/vram/cram/vsram/regs: compared=3600 equal=3600 first_diff=-` |
| `compare_runs.py build/ref/level1 build/run/level1` | `fb 2085/3600 first_diff=413`, `ram 209/168`, `vram 1580/181`, `cram 3600/-`, `vsram 3599/796`, `regs 3597/168` (exactly the rig-versus-reference numbers) |
| `./dev check-game-objects` | `PASS: check-game-objects binaries=3 objects=111 symbols=15647` |
| `./dev check-trace-compare` | `PASS: check-trace-compare` (6 self-test cases) |
| `./dev worklist-summary` | functions total=5145 hand_decompiled=0 translated=5145; code bytes total=311540 translated=311540 |
| `RISTAR_STACK_LOG` level1 3600 | max 37016 bytes; 102 events at 0042E8 -> 006C6C, +352 bytes each; constant 36152 after frame ~1300 |

The game's `--trace-cycles` output reproduces the rig byte for byte: the
3-frame hash is `end 24380 3a36f136e8c81b86` and the first dump records start
at time 784462, both as measured in `docs/notes/trace_format.md`.

