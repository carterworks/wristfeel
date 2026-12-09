# First boot of the whole translated game

This note records the first time the generated C, the platform layer and the
hand-written game functions were assembled into the three game binaries and run.
All commands went through `./dev`.

## Build

`./dev clean` followed by `./dev build` from an empty `build/`:

```
real    1m53.987s
user    7m0.206s
sys     0m6.130s
```

- compiler warnings: 0 (the only `warning:` line is nix's dirty-tree notice)
- sizes after the last rebuild in this task:
  - `build/ristar-headless` 43,906,992 bytes
  - `build/ristar` 43,947,024 bytes
  - `build/ristar-trace` 47,440,824 bytes
- the first clean build produced 41,082,272 / 41,126,400 / 44,456,096 bytes; the
  translator worker's later `tools/m68k/program.py` change (masked returns and
  resuming inside a callee) grew the generated code
- generated C: 43 `gen_NNN.c` files, 18,817 lines in the largest (`gen_024.c`)
- `clang -O2` peak RSS on that largest file: 145,408 KiB (142 MiB), well below the
  600 MB fallback point, so `-O2` is kept for the generated files
- the three links use 111 distinct object files (`check-game-objects` count);
  the trace objects are a separate directory with `-DM68K_TRACE`

`./dev build` runs `rom-check`, then `translate`, then a sub-make with `-j4` for the
three binaries. The sub-make exists because the `gen_NNN.c` list is only known after
translation.

## Segment entry rule (analysis)

The `translate` and `analyze` targets now pass
`--segment FF9000:build/gen/ramcode_ff9000.bin:ff9000` and depend on that file;
`translate` also passes `--replacements src/game/replacements.txt` (today only
`FFEA70 ram_FFEA70`). The analysis treats the target of a static jump, branch,
call or fall-through that crosses into a different segment as a function entry.

`tools/analyze.py` over the real image, with the segment, before and after the rule:

| | functions | instruction starts | tail calls |
|---|---|---|---|
| before | 5124 | 73612 | 6654 |
| after | 5125 | 73612 | 6655 |

The new entry is `fn_FF9000`; `fn_008A82` is now four instructions and ends with
`__attribute__((musttail)) return fn_FF9000(c);`. The first generated line of
`fn_FF9000` is the segment guard:

```c
void fn_FF9000(struct cpu *c)
{
  if (memcmp(&ram[(0xFF9000) & 0xFFFF], seg_FF9000_expected, 2218u) != 0) m68k_trap(c, 0xFF9000u, "RAM code differs from the translated segment ff9000");
```

`build/gen/gen_functab.c` contains `{ 0xFF9000u, fn_FF9000 }` and
`{ 0xFFEA70u, fn_FFEA70 }`.

## check-game-objects

```
PASS: check-game-objects binaries=3 objects=111
```

The target checks every object and library named by the same variables the link
rules use against `oracle/`, `build/oracle/`, `$GPGX_SRC` and `$MUSASHI_SRC`, greps
every `src/*.c`/`*.h` for SDL includes outside `src/platform/backend_sdl.c`, and runs
`nm` on the three binaries with the reference-core symbol pattern
`m68k_execute|m68ki_|m68k_pulse_reset|z80_run|YM2612|genesis_|vdp_ctrl_w|render_line_m5`.

Failure proof: a scratch link under `build/diag/` added Musashi's
`m68kcpu.o m68kops.o m68kdasm.o softfloat.o` (plus memory-callback stubs) to a copy of
the headless link command. `nm` over that binary matched the pattern on 31 symbols,
starting with `m68k_execute`, and the real binaries match 0. Running the check with
`ALL_GAME_OBJS=build/oracle/musashi/m68kcpu.o` prints
`FAIL: check-game-objects oracle object ...` and exits non-zero.

## Reset and first run

`src/platform/main.c` parses the run options, calls `run_begin`, sets the state the
platform reset does not (`a[7] = rd32(0)`, `pc = rd32(4)`, supervisor mode, interrupt
mask 7) and enters `m68k_run`. The ROM's reset vector points at 0x206, which is what the
vector table holds (`SP=00FFFE00 PC=00000206 SR=2700` on a 68000 reset); the first trace
record is `pc=000206 sr=2700 a7=00FFFE00`.

```
$ ./dev run-headless MOVIE=idle FRAMES=600
build/ristar-headless --rom rom/ristar.md --movie movies/idle.txt \
  --out build/run/idle --frames 600 --frame-every 60 --state-every 300
TRAP pc=00023A: USP access
```

- exit status: 3 (the make target also reports the failed recipe)
- message: exactly `TRAP pc=00023A: USP access`
- frames completed: 0. `build/run/idle/hashes.txt` has only its header line
  (`# frame fb ram vram cram vsram regs`), and no frame or state files are written
- last program counter: `0x00023A`
- no `build/run/unknown_targets.txt` is written, so no indirect target is unknown
- `build/ristar-trace` records 14 instructions (`end 14 ee03a59fb840c280`); the last
  dump line is `13 00023A ...`

The translator report for this build is `functions: 5126`, `instructions: 105637`,
`untranslated instructions: 0`. The boot stop is not a missing family: the system
family emulates `move a6, usp` as a deliberate trap because `struct cpu` has no user
stack pointer, and the ROM executes that instruction at 0x23A. The rig (Musashi) runs
it, so the next step is to give the platform a USP and implement the move.

## SDL backend

```
$ ./dev -- env SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy \
    build/ristar --rom rom/ristar.md --frames 120
TRAP pc=00023A: USP access
```

Exit status 3, no other output: the SDL backend initialises with the dummy drivers,
then the game stops at the same instruction. No blocking wait was hit.

## Comparison with the rig

No comparison was run: the game produced no frames, so `build/run/idle/hashes.txt`
has nothing to compare against `build/rig/idle`. The first difference that matters is
earlier: the game traps at 0x23A before frame 0.

## Checks

`./dev test` runs the passing checks in this order, then `analyze`:

```
check-analysis-unit check-db check-cycles check-decode check-difftest-selftest
check-platform-core check-platform-sched check-platform-vdp-io check-backend-sdl
check-vdp-render check-ramcode check-game-objects analyze check-translate
```

and prints `PASS: test 14 checks`. `check-translate` rewrites `build/gen` without the
segment as part of its own test, so the build after `./dev test` has to run
`translate` again; the stamp in `mk/translate.mk` notices the newer `.c` files.

Left out:

- `check-ram-trampoline`: one case now fails. The platform worker's change to
  `src/platform/m68k.h` makes `INSN` defer the instruction cost in `c->pending`
  instead of adding it to `c->cycles` immediately; `src/game/ram_trampoline.c` (and
  its test) still expects the cost in `c->cycles` when the call returns. Output:

  ```
  NOT OK cost-once: cost not charged once
  FAIL: check-ram-trampoline 1 failed
  ```

  Files outside this task; the trampoline or the test has to account for the new
  INSN accounting.
- `check-platform-vdp-io` failed in the first pass with two DMA/FIFO timing
  assertions, and `check-difftest-selftest` failed while the difftest summary format
  was being changed; both pass now and are in the list above.

## 2026-12-09: USP, reset SR, and the first 60 frames

Prerequisites for the 0x23A stop:

- `struct cpu` now has `uint32_t usp`; `move An,usp` and `move usp,An` are plain
  32-bit copies to and from it, with no flag change. `move_usp` is no longer in
  `ALWAYS_TRAPS`; `./dev -- python3 tools/difftest_gen.py --audit` reports
  `always_trap=4 ops` for `system` and `missing=0 a7_variants_missing=0`
  everywhere. `./dev difftest FAMILY=system CYCLES=1 ACCESS=1 ODD=1 IMASK=1`
  fails only the three `move usp,An` cases, because the harness does not yet
  copy `usp` into or out of the reference core: the reference keeps the value
  its own `move a7,usp` case wrote (`0DF29252`), the native side reads 0.
- `m68k_reset` (new, `src/platform/m68k_rt.c`) sets supervisor mode, interrupt
  mask 7 and Z, so the first instruction starts at SR 2704 like the rig;
  `src/platform/main.c` calls it before loading the reset vector.
- `tests/game/test_ram_trampoline.c` now expects the deferred cost: `cycles`
  stays at 100, `pending` is the jmp cost, and their sum is the total.

Build and run:

```
$ ./dev build
0 compiler warnings, exit 0

$ ./dev -- sh -c 'mkdir -p build/diag/bootpre; timeout 120 build/ristar-headless \
    --rom rom/ristar.md --movie movies/idle.txt --frames 60 --out build/diag/bootpre/run; echo status=$?'
status=0
```

No TRAP line and no timeout: all 60 frames completed. `build/diag/bootpre/run/hashes.txt`
has 61 lines (header plus frames 0..59); frame 0 is
`0 82ecc096 d7978eeb d7978eeb c2a8fa9d 8e2318e6 8c147ed2` and frame 59 is
`59 82ecc096 d7978eeb d7978eeb c2a8fa9d 8e2318e6 8d36ccb9`. The fb, ram, vram,
cram and vsram hashes are identical on those two frames and only the register
hash differs, so the game is spinning without drawing. The register hash of the
last frame moved between runs while the io/VDP files churned, so treat it as
unstable and the five identical hashes as the result. `frames/` and `state/`
are empty because this run passed no `--frame-every` or `--state-every`.
`src/platform/vdp_io.c`, `io.c` and `sched.c` were being rewritten by another
worker during this run; that is the first thing to check before reading anything
into the identical frame hashes.
