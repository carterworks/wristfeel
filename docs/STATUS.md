# Status

State described: commit `2c0ae93` ("Log integration checks 0016").  Every number below is followed by the file it was read from.  "logs/0016" means `logs/0016-game-build.log`.

## 1. What this is

Ristar (USA, Europe, August 1994; Sega Genesis, 68000 + Z80) is translated ahead of time from machine code to C and compiled with clang.
Translated functions are then replaced one by one with readable hand-written C, each checked against the translated version.
The game contains no interpreter of game code and no emulator core.

## 2. Headline

| metric | value | source |
|---|---|---|
| functions | 5125 total, 0 hand-decompiled, 5125 translated | logs/0016 (worklist-summary) |
| code bytes found | 311,540 total | logs/0016 (worklist-summary) |
| code bytes inside the ROM image | 311,266 | logs/0016 (analyze) |
| ROM size | 2,097,152 bytes | logs/0016 (analyze) |
| share of the ROM image that is code | 14.8 % | logs/0016 (analyze, `rom bytes percent`) |
| hand-written replacements outside the ROM image | 1: `ram_FFEA70` | logs/0016 (worklist-summary) |

`ram_FFEA70` is the 6-byte level-4 (horizontal interrupt) trampoline that the game builds in RAM at FFEA70 (docs/notes/ram_code.md).

The two code-byte totals differ because they count different ranges.  `analyze` walks the code map only over the ROM image size (tools/analyze.py), so it counts 311,266 bytes.  `worklist` sums the instruction bytes of every function, including `fn_FF9000` in the RAM segment at FF9000 (tools/worklist.py), so it counts 311,540.  The difference is 274 bytes; the same segment holds the 71 instructions that make `./dev translate` report 105,637 instead of `check-translate`'s 105,566 (logs/0016).

## 3. Does it run?

No, not yet.

- `./dev build` makes three binaries — `build/ristar` (SDL2), `build/ristar-headless` and `build/ristar-trace` — with 0 compiler warnings (logs/0016).
- The native game does not boot.  It stops loudly after 14 instructions at `TRAP pc=00023A: USP access` (logs/0016; docs/notes/first_boot.md).  The instruction is `move a6, usp`; the runtime has no user stack pointer yet (docs/translator.md).
- 0 frames are rendered.  `build/run/idle/hashes.txt` holds only its header line and no frame or state files are written (docs/notes/first_boot.md).  Not playable.
- Next work: boot prerequisites (starting with the user stack pointer), then an instruction-by-instruction comparison of the game against the test rig (verification layer 4 in docs/DESIGN.md).

## 4. Evidence and how to re-run it

| check command | what it proves | last result | log |
|---|---|---|---|
| `./dev test` | builds the game, then runs 14 checks (listed below) | `PASS: test 14 checks` | logs/0016 |
| `./dev check-decode` | our decoder agrees with the oracle disassembler on every encoding | `lines=131072 mismatches=0` | logs/0016 |
| `./dev difftest FAMILY=all CYCLES=1 ACCESS=1 ODD=1 IMASK=1` | every instruction family against the oracle 68000 core (table in section 5) | `PASS: difftest`, `total: cases=8694 failed=0` | logs/0016 |
| `./dev analyze` | static analysis over the ROM (section 6) | `PASS: analyze` | logs/0016 |
| `./dev check-translate` | translates, compiles and runs 24 program-level unit tests | `PASS: check-translate functions=5125 instructions=105566 untranslated=0` | logs/0016 |
| `./dev check-game-objects` | the three binaries link 111 objects and no oracle object | `PASS: check-game-objects binaries=3 objects=111` | logs/0016 |
| `./dev rig-run` + `./dev compare-rig` | the rig against the reference emulator (section 7) | report only: `PASS: compare-rig (report only)` | logs/0014-platform-fixes.log |

The 14 checks of `./dev test`, in order (mk/test.mk): `check-analysis-unit`, `check-db`, `check-cycles`, `check-decode`, `check-difftest-selftest`, `check-platform-core`, `check-platform-sched`, `check-platform-vdp-io`, `check-backend-sdl`, `check-vdp-render`, `check-ramcode`, `check-game-objects`, `analyze`, `check-translate`.

For `check-game-objects`, the `nm` scan of the three binaries finds 0 symbols matching the oracle-core pattern in each binary (logs/0016).

## 5. Translator correctness per instruction family

| family | cases | failed |
|---|---|---|
| move | 2492 | 0 |
| arith | 2079 | 0 |
| flow | 608 | 0 |
| logic | 1262 | 0 |
| shift | 680 | 0 |
| bit | 546 | 0 |
| muldiv | 197 | 0 |
| bcd | 52 | 0 |
| system | 207 | 0 |
| misc | 571 | 0 |
| **total** | **8694** | **0** |

Source: logs/0016 (difftest `family` lines and `SUMMARY` lines).

Each case runs 64 random machine states against the oracle 68000 core and compares registers, flags, memory, cycle count, bus access order, odd byte addresses and interrupt mask (logs/0016, the `SUMMARY` lines with `cycles_checked=1 access_checked=1 odd_addresses=1 imask_varied=1`).  All 45,799 valid first opcode words have an emitter: `tools/difftest_gen.py --audit` reports `missing=0` for every family (logs/0016), and the count 45,799 is recorded in the log's commit list.

## 6. Static analysis

- 5125 functions, 73,612 instruction starts, 0 illegal instructions reached, 0 overlaps (logs/0016, analyze).
- Jump tables: 610 sites, 593 recovered, 5086 entries, and 17 sites that cannot be recovered statically (logs/0016, analyze).  The 17 take their targets from RAM object pointers or computed registers; their observed edges are in `db/indirect.txt`, and a target that has not been seen traps loudly (docs/notes/jump_tables.md).
- Coverage of the reference runs: idle 4651 of 4651 executed instruction starts found; level1 9226 of 9226 (logs/0016, analyze).
- ROM bytes: code 311,266, vectors and header 512, unknown 1,785,374 (logs/0016, analyze).  "Unknown" means data, or code the analysis has not reached yet.

## 7. Platform layer against the reference emulator

The rig (`build/oracle/rig`) runs the oracle 68000 core on our platform layer.  On the first 168 frames it equals the reference emulator in every compared column for both movies: `fb`, `ram`, `vram`, `cram`, `vsram` and `regs` each report `compared=168 equal=168` in `rig-level1-first168` and `rig-idle-first168` (logs/0014-platform-fixes.log).

Totals over the whole movies (logs/0014-platform-fixes.log; also docs/notes/platform_fixes.md):

| column | level1, 3600 frames: equal | first difference | idle, 3000 frames: equal | first difference |
|---|---|---|---|---|
| framebuffer | 2085 | 413 | 2593 | 413 |
| work RAM | 209 | 168 | 488 | 168 |
| VRAM | 1580 | 181 | 2496 | 181 |
| CRAM | 3600 | - | 2958 | 2578 |
| VSRAM | 3599 | 796 | 2585 | 2577 |
| VDP registers | 3597 | 168 | 2999 | 168 |

Known causes of the remaining differences (docs/notes/platform_fixes.md):

- Interrupt entry: the reference charges 50-59 CPU cycles depending on the E-clock phase; this platform charges a fixed 44.
- FIFO stall exit: the reference ends a stalled data-port write one instruction cost after the slot; this platform ends it at the slot.
- The two 68000 cores count per-instruction cycles slightly differently; that is the Musashi/GPGX per-instruction cycle-count difference named in docs/notes/platform_fixes.md.

## 8. Worker waves

Wave 1, instruction families: 7 work items — logic, shift, bit, bcd, muldiv, misc and system — were integrated in logs 0011-0015.  Each log ends with the family's difftest passing and a commit (logs/0011, 0012, 0013, 0015).  logs/0012 records `WAVE shift: ACCEPT`, `WAVE bit: ACCEPT`, `WAVE bcd: ACCEPT` and `WAVE muldiv: ACCEPT`; no log contains a `WAVE ...: REJECT` line.  The 300-state stress runs use seed 20261209 (logs/0012, 0013, 0015).

Hand-decompilation wave: not started.  0 functions are hand-decompiled (logs/0016, worklist-summary).  The per-function verifier does not exist yet; `docs/briefs/decompile-function.md` starts with "DRAFT - do not brief a worker with this yet".

## 9. Reviews

Review 0001 (Claude Opus 5.5) covers the translator and the runtime core: docs/reviews/0001-translator-runtime.md, findings F1-F11.

| finding | description (from the review heading) | state |
|---|---|---|
| F1 | call does not continue at its return address (silent wrong code) | fixed in 9f9e17a |
| F2 | game and rig disagree on the time at which an instruction's I/O happens | fixed in 9f9e17a |
| F3 | `./dev test` never runs the instruction difftests | in progress |
| F4 | interrupt entry does not apply the resume rule | fixed in 9f9e17a |
| F5 | unbounded C stack where tail calls are not guaranteed | fixed in 9f9e17a |
| F6 | return PCs are not masked to 24 bits | fixed in 9f9e17a |
| F7 | after interrupt entry, the game may sync before the handler's first instruction; the rig cannot | in progress |
| F8 | difftest blind spots that matter for I/O-heavy code | addressed by b0057fe and 56f59f2; the new harness options found a real bug: the bus order of long stores with predecrement |
| F9 | RAM segment guard is entry-only and costs a 2218-byte memcmp per call | open, recorded as a known limit |
| F10 | hand-written replacements have no cycle/sync contract | open, recorded as a known limit |
| F11 | "left supervisor mode" trap reports a stale address | fixed in 9f9e17a |

The commits are named in logs/0016 (`git log --oneline`): 9f9e17a "Fix review 0001 findings: call continuation, deferred cycle charge, interrupt resume, guaranteed tail calls, 24-bit addresses, trap address"; b0057fe "Difftest: optional checks of bus access order, odd byte addresses and varying interrupt mask"; 56f59f2 "Fix bus order of long stores with predecrement (move.l, movem.l): low word first, as the 68000 does".

The reviewer did not see `tools/m68k/families/misc.py` or `tools/m68k/families/system.py`; both were written after the review (docs/reviews/0001-translator-runtime.md, Open questions; logs/0016).  A second review is owed.

## 10. Not done / known limits

- No sound.  The Z80 sound driver is not translated and there is no FM/PSG synthesis, so the game is silent (docs/DESIGN.md section 7).
- The SDL2 backend (window, keyboard and controller mapping) exists and passes its unit check (`check-backend-sdl` in mk/test.mk), but it has never shown a running game: with dummy drivers it stops at the same instruction as the headless build (docs/notes/first_boot.md).
- The browser build has not started (docs/DESIGN.md section 12).
- The renderer is only compared with the reference on the states of the two movies (180 states, `exact=180/180`, logs/0014-platform-fixes.log); screens or VDP modes those frames do not reach have no comparison.
- `trap #1` at four addresses (`0x0425DA`, `0x03E484`, `0x03E746`, `0x03E9CA`), and `stop`, `reset` and `illegal`, trap by design.  The four trap instructions were never executed in the reference runs (docs/translator.md; `build/gen/used_ops.txt` reports `trap 4 0`).
- CLR's read-before-write is not checked by the oracle harness: the oracle core only writes, a real 68000 reads the destination first (oracle/difftest/selftest_cases.c).
- `./dev check-ram-trampoline` FAILS at commit 2c0ae93: `NOT OK cost-once: cost not charged once`.  The test still expects the instruction cost in `c->cycles` when the call returns, while the current `INSN` leaves it in `c->pending`; it is being fixed and is not part of `./dev test` (logs/0016; docs/notes/first_boot.md).

## 11. Tracked goals

(a) Native playable game: SDL2 window, input, sound.
(b) Browser build: the same C game compiled to WebAssembly with Emscripten and its SDL port.  No interpreter.  The game-links-no-oracle check applies to the wasm build too.  The frame loop returns to the browser once per frame; no blocking sleeps or file-system assumptions in game or shared platform code.  The user picks their own ROM file in the page.  The wasm bundle is never committed.  Planned command `./dev web`, with a node smoke test that compares a frame hash with the native headless build.  Guaranteed tail calls need the compiler flag `-mtail-call` (docs/reviews/0001-translator-runtime.md, F5).  Starts after the native game boots and renders (docs/DESIGN.md section 12).
(c) Hand-decompile functions one by one, each checked against its translated version.

## 12. Licences

| component | where used | licence |
|---|---|---|
| Genesis Plus GX (reference emulator) | oracle only: `build/oracle/refemu`, tests and comparison; never linked into the game | non-commercial, modifications must be published (docs/notes/licence_audit.md); flake.nix fetches it as a test-only source |
| Musashi 68000 core | oracle only: difftests and the rig | not stated in this repository; flake.nix fetches github:kstenerud/Musashi as a test-only source |
| SDL2 | the game's window, input and audio backend (`src/platform/backend_sdl.c`) | not stated in this repository; provided by nixpkgs as `pkgs.SDL2` in flake.nix |
| project code | `src/`, `tools/`, `docs/` | no licence file is present in the repository |

An audit (docs/notes/licence_audit.md) classified the 108 functions of src/platform: 77 own, 28 similar in structure, 3 transcribed from the reference emulator (`vdp_dma_update`, `vdp_read_status`, `fifo_schedule_write`) plus two copied tables (`fifo_timing_h32`, `fifo_timing_h40`); `hint_tick` and `io_reset` are also on the required rewrite list, `hcounter_h40`, `vdp_read_hv`, `pad_read` on the recommended list.  Conservative decision: all of them (and `fifo_completion`, which uses the tables) are being rewritten from the behaviour specification docs/hw/platform_spec.md by a worker who does not read the reference source.  Until that rewrite is committed the history contains the transcribed versions (commits up to 2c0ae93); nothing has been published.

The audit names the 3 transcribed functions and lists 28 as similar; 77 own is the rest of the 108 functions it covers.

## 13. Conservative decisions taken without asking

- The licence rewrite of the platform functions and tables listed in section 12.
- The game ships silent rather than use a third-party sound core.
- An unknown indirect jump target traps instead of falling back to any interpreter.
- The browser build is scheduled after the native game boots and renders.

## 14. Where things are

- `tools/` — translator, decoder, cycle table, static analysis, difftest generator, work list.
- `src/platform/` — hand-written port layer: CPU state and runtime, bus, scheduler, VDP, I/O, host backends.
- `src/game/` — hand-written replacement functions (`replacements.txt` lists them).
- `build/gen/` — generated C, a build product, never committed.
- `oracle/` — test-only reference emulator, 68000 core, difftests and rig.
- `db/` — analysis database: entries, indirect edges, names, claims.
- `tests/` — check drivers; `movies/` — input movies.
- `logs/` — check logs written by integrator tasks.
- `docs/briefs/` — task templates; `docs/notes/` — measurements and first reports; `docs/hw/` — hardware behaviour specifications.

## 15. Unverified

- The commit id `2c0ae93`: no repository file records it, because it is the commit that adds this document.  It was supplied with the task and is the state every other line describes.
- `./dev trace-compare`: no make target of that name exists in the repository (checked `mk/` and `Makefile`).  The planned layer-4 comparison is described in docs/DESIGN.md section 9; the rig has `--trace-hash`/`--trace-dump` and `build/ristar-trace` records a trace, but no compare target exists at this commit.
- Divide instruction timing: the claim is that the oracle core uses the worst case while the reference uses the exact time.  No note or log in the repository says this; docs/notes/platform_fixes.md only records a general "Musashi/GPGX per-instruction cycle-count difference".
- The four `trap #1` addresses: they appear only in generated C (`build/gen/gen_003.c`, `build/gen/gen_028.c`), which is not committed.  The committed docs/translator.md says "four `trap #n`" without addresses, and `build/gen/used_ops.txt` gives the count 4 with 0 executions.
- The wave-1 workers' model ("DeepSeek V4.1 Flash"): no file names it.  Explicit `WAVE ...: ACCEPT` lines exist only for shift, bit, bcd and muldiv (logs/0012); the other three items are accepted only in the sense that their checks pass and they were committed.
- Licence texts for SDL2 (said to be zlib) and Musashi: no licence file is present in the repository, and flake.nix only names the two sources.
