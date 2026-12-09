# Lockstep: game against the rig

Target: `idle`, frames 0-600, instruction trace (with times) and all six
frame columns identical between `build/ristar-headless`/`build/ristar-trace`
and `build/oracle/rig`. Times are platform master clocks, the field specified
in `docs/notes/trace_format.md`; `TRACE_CYCLES=1` selects it on both sides.

Before this task the game matched the rig's instruction trace for `idle`
frames 0-2 (24380 instructions) but work RAM differed from frame 168 and VRAM
from frame 215, because interrupts were accepted at a different time.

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

## Final gate

| command | result |
|---|---|
| `./dev test` | `PASS: test 18 checks`; difftest `total: cases=8700 failed=0`; check-translate `unit tests: 32 passed`, `warnings: 0` |
| `./dev check-platform-core` | `PASS: check-platform-core` (21 tests, all `ok`) |
| `./dev trace-compare MOVIE=idle FRAMES=600 TRACE_CYCLES=1` | `trace: identical instructions=7185565 (time included)`, `PASS: trace-compare` |
| `compare_runs.py build/rig/idle build/run/idle --max-frames 600` | `fb/ram/vram/cram/vsram/regs: compared=600 equal=600 first_diff=-` |
| `./dev check-game-objects` | `PASS: check-game-objects binaries=3 objects=111 symbols=15585` |
| `./dev check-trace-compare` | `PASS: check-trace-compare` (6 self-test cases) |
| `./dev trace-compare MOVIE=idle FRAMES=3000 TRACE_CYCLES=1` | `identical instructions=34126904`, all six columns 3000/3000 |
| `./dev trace-compare MOVIE=level1 FRAMES=3600 TRACE_CYCLES=1` | stops at instruction 9604701, row 13 above; frames 0-798 equal in all six columns |

The game's `--trace-cycles` output reproduces the rig byte for byte: the
3-frame hash is `end 24380 3a36f136e8c81b86` and the first dump records start
at time 784462, both as measured in `docs/notes/trace_format.md`.

