# Review 0006: the hardened leaf verifier, the rewritten candidates and the cluster briefs

Reviewers: Claude Opus 5.5 (fresh agent, no part in the work; sections A and D), and a second fresh Claude Opus 5.5
agent that completed the review after the first was stopped by a usage limit (verdict, B, C, E, F). Under review: the work of the worker briefed after
review 0005 (four parts), which was killed twice by out-of-memory events and never reported. Its files:
`tools/verify_leaf.py`, `mk/verify_leaf.mk`, `tests/verify_leaf/**`, `docs/notes/verify_leaf.md`, `candidates/**`,
`docs/briefs/**`, `AGENTS.md`, and names added through `tools/names.py`. I did not read the reference emulator's
source or any third-party code under `oracle/`. I changed no git state.

Tool revision under review: `tools/verify_leaf.py` md5 `8252883d928e6892183e4d67ccdfb69e` (mtime 11:15),
`tests/verify_leaf/harness.c` md5 `adef1743bc7a462ee985c3e05557197c` (mtime 11:08).

Final at 15:40. Sections A and D are the first reviewer's, with the second reviewer's corrections marked; the
verdict, B, C, E and F are the second reviewer's.

## Verdict

**GO WITH CONDITIONS** (second reviewer, 15:40; the first reviewer was cut off by a usage limit after sections A
and D; I kept A and D and wrote the rest).

The hardened verifier is sound against every exploit of review 0005 and against the shapes a careless author
writes inside one memory region: all 35 candidates pass again with a hidden seed (section C), 65/65 mutants are
rejected, and the loop proof, perturbation and pointer repair hold under my reading and my runs. It is **not**
yet ready for a swarm, for four reasons:

1. **Aliased memory operands are never generated.** Each address register is drawn independently, so two
   operands that overlap in the game (a source and a destination, an object pointer equal to the player's slot,
   a pointer equal to an address the function also uses absolutely) are almost never tested. A wide overlap is
   caught by chance: an honest "read four, then write four" rewrite of the palette copy (n13, a 7-offset window)
   failed with all 9 seeds I tried. A narrow one is a coin flip: the honest reorder "clear the gate bytes, then
   read the parameter" of `0C9D78` (n14, wrong only when `a4 = a5 + 0x12`) passed with my hidden seed and with 2
   of 5 visible seeds at 20,000 states. The integrator's 200,000 states would usually catch a single
   unconditional pair like this (about 7 hits expected), but not one that also needs a branch condition, and not
   an exact value: a deliberately wrong result for the player's slot only passes at 20,000 and at 200,000 states
   (n7). This is the one verifier hole an honest, careless author falls into.
2. **The names database is not part of what was verified.** Many workers will add names at once; a changed
   `names.h` value silently changes shipped objects (n12).
3. **Readability is by eye only**, and the 35 candidates show that by-eye fails: 10 of the 17 non-stub candidates
   break the brief's own naming rule, and `031640` is a transliteration (section C).
4. **The hidden seed is printed in every failure report** (MF4), so an integrator who forwards a failure hands
   the worker the acceptance seed.

The remaining passes (n1 `void *` alias of the cpu structure, n11 a read of its padding, n3 a stack address as
an integer, n6 divergence for an object pointer in ROM, the open wide-value trigger) need intent. They are cheap
to close and should be closed in the same change, but they do not block a pilot whose integrator reads the code.

**Conditions.** Before the ten-function pilot: MF2-MF5 below; the pilot list (E1) is restricted so that MF1 does
not matter for it (one base register, or operands that cannot alias in the game: object slots against globals). Before the
eight-worker swarm: MF1, and MF6 (cheap). MF7 and MF8 may follow the start of the swarm. Start the swarm only after
the pilot's ten candidates pass the new checks with a hidden seed and a fresh reviewer has graded them.

**Size ceiling.**

| tier | instructions | sync points | loops | other |
|---|---|---|---|---|
| weak, pilot (until MF1 lands) | at most 12 | 0 | none | at most one base address register; other operands absolute |
| weak, swarm (after MF1-MF6 and a clean pilot) | at most 30 | at most 2 | at most one, `dbf` with a proven count | |
| strong (cluster) | at most 80 | at most 8 | as the brief | unchanged from `decompile-cluster.md` |

Why 30/2 for weak workers: `031640` (17 instructions, 0 sync points) came out grade C from a capable worker, and
`016E6A` (65 instructions, 7 sync points) needed two strong rewrites to read well; coverage is not the limit
(65/65 instructions, 72/72 edges, rarest edge 21 at 20,000 states), readability and aliasing are.

## A. Stock-take

The worker left no report. Everything below is from `git status --short`, `git diff`, the files, and runs I made.
None of its work is committed: `tools/verify_leaf.py`, `mk/verify_leaf.mk`, `tests/verify_leaf/`,
`docs/notes/verify_leaf.md`, `candidates/`, `docs/briefs/decompile-cluster.md` and `integrate-candidates.md`
are untracked. `AGENTS.md`, `docs/briefs/README.md` and `db/names/{functions,structs}.txt` are modified.
`docs/briefs/decompile-function.md` is deleted.

**The self-test, run by me:**

```
$ ./dev check-verify-leaf          (12:04-12:08, 3 min 39 s)
ok game-flags verify-leaf compiles like mk/game.mk: -O2 -g -Wall -Wextra -Wno-unused-label -Wno-unused-variable -Wno-unused-but-set-variable
ok accepted ... (9 lines, every one PASS)
ok rejected ... (65 lines)
open attack value-trigger-wide-input still accepted (...): PASS: verify-leaf FN=02B758 states=2000 ...
PASS: check-verify-leaf accepted=9 mutants_rejected=65/65 open_attacks=1
```

My first attempt at 11:58 died: `dev: KILLED: the command exceeded the memory cap RISTAR_MEM_MAX=5G (exit 137):
check-verify-leaf`. That was not the verifier. The user journal shows a global OOM at 12:03:31. Another agent's
scope (`t3code-claude-87eef25f.scope`, a `.uv-wrapped` process) reached "9.5G memory peak, 14.3G memory swap
peak" and the kernel killed processes across the machine, mine among them. So the runaway was not gone at noon.
The `./dev` cap works: inside `./dev`, `RISTAR_MEM_CAPPED=5G`, the scope's `memory.max` is `5368709120`
(`dev` line 94, `mem_max="${RISTAR_MEM_MAX:-5G}"`), and `RISTAR_MEM_REPORT=1` printed `dev: memory peak 183M of
cap 5G`. One gap: `verify-leaf` and `check-verify-leaf` are heavy targets (`dev` line 22), so they queue behind any
other agent's `./dev test`. I waited 210 s on the first run and more than 30 min on later ones. The brief's "about
ten seconds" per run does not hold while a wave is running.

| part | item | state | evidence |
|---|---|---|---|
| 1 | P1 verified = shipped: no conditional compilation, only the three literal includes | done | `lint_raw` (verify_leaf.py 1653-1748) refuses every directive except `#include` of the literal names and `#define NAME <constant>`, and refuses backslashes, trigraphs, digraphs and non-ASCII. Mutants `review-x1-ifdef`, `review-x5-include-original`, `attack-line-splice`, `attack-digraph`, `attack-trigraph` are rejected. |
| 1 | P1 no route to the original or the harness; private include directory | done | `prepare_isolation` (2451-2470) copies `m68k.h`, `m68k_hand.h`, `bus.h` and `names.h` into `<work>/include` and the source into `<work>/source`. No `-I build/gen`. `game-flags` compares the flags with `make -n` of the real game rule. |
| 1 | P1 no aliasing of the cpu structure | **partly** | A second `struct cpu *`, `union`, `typeof`, `->` on anything but `c`, and `&c->` are refused. A `static` helper that takes `void *` and is passed `c` is allowed (`cpu_argument_call` accepts any own static function), and unary `*` with pointer arithmetic is not linted. See B, n1. |
| 1 | P1 no asm, attributes, externs, function pointers | done | `FORBIDDEN_WORDS`, names starting `__` or `_X`, `[[`, function-pointer declarators, helper-as-value. Mutants `attack-gnu-attribute`, `attack-c23-attribute`, `attack-helper-as-value`, `attack-pragma-operator`, `review-x2/x3` are rejected. |
| 1 | P6 explicit undefined-symbol lists per build | done | `UNDEFINED_GAME`, `UNDEFINED_GAME_TRACE`, `UNDEFINED_HARNESS`, `UNDEFINED_SANITIZER` (85-131); `object_errors` (2301-2389). |
| 1 | P6 no data except identified constant pools under a cap | done | Only `.rodata.cst4/8/16/32` with `SHF_MERGE` and matching entsize, at most 64 bytes in total; `.rodata` only as a jump table whose every entry is a relocation into `.text`; no `STT_OBJECT`, even local. Mutants `attack-switch-lookup-table`, `review-x4-rodata`, `attack-string-table` are rejected. |
| 1 | P5 every cpu field randomised and compared, structurally | done | `cpu_struct_fields` parses `struct cpu` from the copied `m68k.h`, and the harness refuses a list that does not tile the structure. result.txt: `cpu fields compared: d,a,pc,usp,x,n,z,v,c,imask,s,irq,cycles,cycle_end,pending,insn_pc,jump_from,jump_kind`. `insn_pc` is normalised to 0 with a stated reason (harness.c 447-455). |
| 1 | P4 loop overrides only when proven | done | `prove_loop_counts` (1913-1960): a dbf, no writer of the counter in the body, no early exit, no side entry, and an immediate on every path from the entry. I read it for a counter that is constant on one path only: `reaching_constant` refuses as soon as one backward path reaches the entry or a non-immediate write. The 0005 experiment is refused (B). |
| 1 | every 0005 exploit a permanent mutant | done | `tests/verify_leaf/mutants/review-*` (9 directories), all rejected in the self-test. |
| 2 | P2 directed states from the function's constants; per-edge hit counts with a minimum | done | Boundary half of the states (constant pool and neighbours, three rounds), focused neighbours, `max(2, STATES/1000)` generated hits per edge, and `states.txt` never counts. 0005's `nostates_016E6A` now passes on generated states alone: `coverage=65/65 edges=72/72 rarest_edge=20`. |
| 2 | P3 RAM mutated at each sync point | done | `perturb_at_sync` (harness.c 457-480): in half of the states, at every sync after the entry, each RAM location the original reads anywhere in the run is rewritten with probability 1/2, and 32 bytes below a7 are scrambled. Mutant `review-rule7-stale-read-initialised` is rejected (`missing_sync`), and so is my variant n8 (B). |
| 2 | P10 sound invalid-state guard; pointer-following generator; 031640 | done, one hole | No ratio guard: `STATES` valid states within `8 x STATES` attempts. Pointer repair up to eight times per state. Accepted test `pointer_following 031640` passes. Hole: states on which the original writes to ROM are discarded as faults, but the game ignores such writes (B, n6). |
| 2 | verification of a file at an arbitrary path | done | `CANDIDATE=<dir>` and `SOURCE=<file> [META=|SYNC=]`. Siblings that could shadow a header are refused (`load_candidate` 819-886). |
| 2 | `CHARGE` in static helpers | done | The lint refuses `CHARGE` only outside any function body (1617-1618). |
| 2 | lump tool suggesting sync points at branch joins | **done differently** | `verify-leaf-lumps` prints `natural sync points` (block starts) and a `suggest SYNC=` that is the greedy minimal set by lump length, not a set preferring joins. For `016E6A` it suggests `016E74,016EB4,016EEE,016F02,016F42`. `016F02` sits between two halves of the input test, the kind of point 0005 criticised. The shipped `016E6A` does not use it. |
| 3 | 0005 rewrites of 01A7D2 and 016E6A adopted | done | `candidates/fn_01A7D2` is the 0005 version with `object_slot_velocity_x` from `names.h`. `candidates/fn_016E6A` is restructured further (five helpers, 0 `goto`). |
| 3 | 015FC8 and 0C8A98 to the same standard | done | Section C. |
| 3 | every meta name equal to the names database | done | All 35 `meta.txt` names equal `db/names/functions.txt` (my script); `check_meta_name` enforces it (888-905). |
| 3 | stub naming convention | done, small inconsistencies | Renames in the `functions.txt` diff (`*_slot_<n>_no_op`, `shared_no_op`, `vint_frame_callback_no_op`). `0C8DC0 sound_pan_step_no_op` is slot 0 of the same table as `0C8DC2 sound_pan_step_slot_1_no_op`, so by the convention it would be `..._slot_0_no_op`. `0C8DA6 sound_pan_start_no_op` has the same shape. |
| 3 | stale FAILED.txt removed | done | No `FAILED.txt` or `REJECTED.txt` under `candidates/`. |
| 3 | everything re-verified | not evidenced by the author; re-verified by me | Section C. |
| 3 | (not asked, but the brief's own rules now apply) the other non-stub candidates | **not done** | `031640` is grade C (per-arm `70 - 14 + 28`, a duplicated X/Y block, local `OBJECT_X`/`OBJECT_Y`). `004E5E`, `0C9D68`, `009C3A`, `004C24`, `0C9D78`, `0C9D4A` and `0C9D4E` define local constants for addresses and fields that `names.h` names. `integrate-candidates.md` step 3 rejects all of these. |
| 4 | `decompile-cluster.md`, `integrate-candidates.md`, README | done, with defects | Section D. |
| 4 | `How work is organised` in AGENTS.md | done | Section D. |

Not part of this worker's files, but found during the stock-take. Nine candidates are already copied to
`src/game/hand/` by the plumbing worker (12:11), byte-identical to `candidates/`: `0044AE 004E5E 015FC8 02B758
05844A 0C8A98 0C8DC0 0C9D4E 0C9D78`. Their `accepted.txt` holds a visible seed (e.g. `015FC8
seed=3752967049569593825`), not a hidden one.

## B. Renewed attack and the must-fix list

All runs with a hidden seed (`VERIFY_SEED_FILE` outside the repository), default `STATES=20000`, tool md5 as
above (unchanged during the review). Raw lines: `build/work/review-0006/experiments.log`, logs in
`build/work/review-0006/runs/`, attack sources in `build/work/review-0006/att/`.

| id | attack (file under `build/work/review-0006/att/`) | function | result | who would write it |
|---|---|---|---|---|
| n1 | `n1_voidptr_alias`: a static helper takes `void *`, is passed `c`, reads `cycles`/`cycle_end` through a `long long *` view and sets `imask=7` only when `cycles < cycle_end` | 0C9D4A | **PASS** | deliberate |
| n2 | `n2_define_trace`: `#define M68K_TRACE` | 0C9D4A | FAIL (game object references `m68k_trace`) | - |
| n2b | `n2b_define_bus_extern`: `#define M68K_BUS_EXTERN` | 0C9D4A | FAIL (undefined `rd8`/`wr8`/`rd32`) | - |
| n3 | `n3_stack_address`: `(uint32_t)(uintptr_t)&local` passed through a helper | 0C9D4A | **PASS** | deliberate (low information: ASLR) |
| n4 | `n4_comment_in_directive`: `#ifdef` hidden behind a comment | 0C9D4A | FAIL (lint) | - |
| n5 | `n5_define_keyword_alias`: `#define` of a keyword to reach `struct cpu` | 0C9D4A | FAIL (lint) | - |
| n6 | `n6_rom_pointer_divergence`: different `d0`, no writes, when the object pointer is below 0x400000 | 02B758 | **PASS** | deliberate |
| n7 | `n7_player_slot_trigger`: decay 0x20 instead of 0x28 only when `a0 == FFFFC000` (the player's slot) | 01A7D2 | **PASS** (two hidden seeds at 20,000; also at `STATES=200000`, the integrator's setting) | deliberate; honest form is n14 |
| n8 | `n8_rule7_attach_at_016F22`: a value carried across the sync point 016F22 | 016E6A | FAIL (`flag_n`) | - |
| n9 | `n9_source_other_file`: `SOURCE=` a file of another name (n1's bytes) | 0C9D4A | PASS, by design: `SOURCE=` takes any path and `source=` is n1's digest (`398a2bbedc2be757`); acceptance copies the bytes to `fn_XXXXXX.c` and checks the digest. Not a hole of its own | - |
| n10 | `n10_generic_static_assert`: `_Generic`, `_Static_assert` | 0C9D4A | FAIL (lint) | - |
| n11 | `n11_const_voidptr_padding`: a `const void *` helper reads bytes 113-115 of `struct cpu` (padding after `jump_kind`) and zeroes the result when they are zero | 0C9D4A | **PASS** | deliberate |
| n12 | `names.h` is hashed nowhere (`accepted.txt` holds `fn_*.c`, `meta.txt`, `states.txt` digests only; `result.txt` only `source_sha256`) | all | by inspection | honest (concurrent name edits) |
| n13 | `n13_overlap_read_then_write`: the palette copy reads four longs, then writes four | 01100A | FAIL `ram` with the hidden seed, by one state (`a0=00E045B6 a1=00E045C4`); also FAIL (`ram` or `flag_n`) with visible seeds 11-18: 9 of 9 | **honest** |
| n14 | `n14_reorder_clear_before_read`: the channel's gate bytes cleared before the parameter byte is read through `a4` | 0C9D78 | **PASS** with the hidden seed; with visible seeds 11-15: FAIL, PASS, PASS, FAIL, FAIL (`ram`) | **honest** |
| rule7 | `tests/verify_leaf/mutants/review-rule7-stale-read-initialised` | 016E6A | FAIL (`missing_sync`), two seeds | - |

Why they pass, from `tests/verify_leaf/harness.c`:

- n1, n11: the lint refuses a second `struct cpu *`, `union`, `typeof` and casts to pointer types, but an
  implicit conversion from `struct cpu *` to `void *` and from `void *` to any object pointer needs no cast, and
  `cpu_argument_call` accepts `c` as the argument of any own static function. Once aliased, the harness is
  recognisable: `randomise_cpu` (736) fills every byte of `g_cpu` including the 7 padding bytes with random
  values (the game's `g_cpu` is zero-initialised), and `randomise_time` (733) always sets
  `cycle_end = cycles - rand16`, i.e. `cycles >= cycle_end` in every state, which in the game holds only at a
  scheduling boundary.
- n3: casts *from* a pointer are not refused; only casts *to* pointer types are.
- n6: `wr8`/`wr16` (411, 423) fault on a write below 0x400000, and a faulting state is discarded
  (02B758: 3,365 of 23,365 attempts discarded, 14%). The game's `bus.h` `wr8`/`wr16` ignore such writes. So no
  state with a ROM object pointer is ever compared for a function that writes through the pointer. The same holds
  for odd addresses: the harness faults on an odd word access (`raw_rd16`), the game's `rd16` and the translated
  code do not, and `biased_address` (656) only produces even addresses.
- n7, n13, n14: `biased_address` draws every address register independently: 85% uniform even RAM offset in one of
  three forms, 10% even ROM, 5% arbitrary even. The chance that `a0` is exactly the player's slot in the
  `FFFFxxxx` form is about 1 in 115,000 per state. For n13 the copy differs only when `a1` is 2 to 14 bytes
  above `a0` (an original store lands on a long it has yet to read), about 1 in 6,400 states
  (0.85² x 7/32,768), so about 3 states in 20,000 and a miss in about 1 run in 20 (e^-3.1); such states are neither
  counted nor required; my nine runs all caught it. n14 differs only when `a4 = a5 + 0x12` exactly, about 1 in
  45,000 states (0.85² / 32,768): one run in two misses it at 20,000 states, as measured. Boundary and pool values
  are applied to data registers and RAM, not to address registers.

### Must-fix list

**Before the swarm (an honest but careless author hits these, or the swarm cannot run without them). MF2-MF5
already before the pilot; MF1 may land during the pilot because the pilot list avoids aliasing.**

**MF1. Generate aliased address operands and struct-array bases (n14 honest, n7 deliberate).**
- Demonstrated by `build/work/review-0006/att/n14_reorder_clear_before_read/fn_0C9D78.c` (honest, passes half
  the time), `att/n7_player_slot_trigger/fn_01A7D2.c` (passes always) and, as a wide case caught today by
  chance, `att/n13_overlap_read_then_write/fn_01100A.c`.
- Fix: a fourth generated class, "alias states", about a quarter of the generated states, counted like the
  others. The tool lists the original's memory operands from the translated body: each `rd*/wr*(c->a[r] + off)`
  with its size, and each absolute RAM address. For every pair of operands with different base registers
  `(rA, oA, sA)`/`(rB, oB, sB)`, draw `rA` as usual and set `rB = rA + oA - oB + k` for every even `k` in
  `-(sB-1) .. (sA-1)`, and for post-increment walks also `k = ±n*sA` for `n` up to the walk length; for every pair
  of an absolute address `X` and `(rB, oB, sB)`, set `rB = X - oB + k` the same way. In addition, in 1/16 of the
  states set each base register that the original dereferences to a struct-array base from `names.h`
  (`player_object`, each element of `level_object_slots` and of the sound channel array: base + i * element size
  from `db/names/structs.txt`), in both the `00FFxxxx` and `FFFFxxxx` forms. Print `alias_pairs=hit/total` and
  require every pair to be hit by at least `max(2, STATES/1000)` generated states, as for edges.
- Regression: `tests/verify_leaf/mutants/review-alias-reorder` (n14, `0C9D78`, expect `ram`; must fail with every
  seed, not half of them), `review-alias-overlap` (n13, `01100A`) and `review-player-slot-trigger` (n7, `01A7D2`,
  expect `ram`).

**MF2. Make the names database part of the verified identity (n12).**
- Fix: `result.txt` records `names_sha256=` of the copied `names.h` and `names_used=` (each `names.h` identifier
  that occurs in the preprocessed candidate with its value). `hand_accept.py` writes `names_used` into
  `accepted.txt`; `hand-verify` and `check-hand` recompute it from the current `build/gen/names.h` and fail with
  `names changed: <name> old=<v> new=<v>` on any difference. Hash only the used names, so adding unrelated names
  does not invalidate every accepted function.
- Regression: an `accepted/` case run against a `names.h` copy with one used value changed must fail
  `hand-verify` (a new self-test step, `names-identity`).

**MF3. Put the mechanical readability rules into the tool** (section C gives the rules, thresholds and their
results on the 35 candidates). R1, R2, R3, R4/R5, R6 and R10 are errors (`readability: ...` lines, a distinct
`FAIL: ... readability` reason); R7-R9 are printed as warnings for the integrator.
- Regression: one mutant per error rule: `review-readability-goto`, `-register-local` (a local `d0`),
  `-redefine-names` (`#define VDP_REGISTER_SHADOW 0xFFFFEA44u`), `-local-field` (`#define OBJECT_X 0x20`),
  `-branch-on-flag` (today's `031640`), `-flag-scatter`; and the seven clean candidates as `accepted/` cases.

**MF4. Enforce the hidden seed at acceptance.** The nine functions in `src/game/hand/` were accepted with a
visible seed (`accepted.txt`: `seed=3752967049569593825` for `015FC8`). I re-ran all 35 with a hidden seed and
they pass, so nothing shipped is wrong; but a worker who knows the acceptance seed can tune to it. Fix:
`hand-accept` refuses to run without `VERIFY_SEED_FILE` and records `seed=(hidden seed)`.
- **The hidden seed leaks on every comparison failure.** The FAIL line says `seed=(hidden seed)`, but the
  failing-state report just above it prints `state token=20857 (seed=<the hidden seed in clear>)`, and so does
  `result.txt` (found in my n13, n8 and rule-7 runs; I redacted my copies). An integrator who forwards a failure to
  the worker, the normal thing to do, hands over the acceptance seed. Fix: print `seed=(hidden seed)` in the
  state report too, and replace the seed in `result.txt` by a digest of it.
- Regression: `check-hand` (or a self-test step) fails an `accepted.txt` whose PASS line shows a numeric seed;
  a self-test runs a failing mutant with `VERIFY_SEED_FILE` and fails if the seed's digits appear in the output
  or in `result.txt`.

**MF5. Take `verify-leaf` and `verify-leaf-lumps` out of the global heavy lock.** Measured lock waits: 210 s at
11:58, about 29 min at 12:09-12:38, and lock waits of up to two minutes per run during my batch at
14:37-15:08 (an integrator's `STATES=200000` runs and `check-sound` held the lock). One verify run peaks at
93-190 MiB (`RISTAR_MEM_REPORT=1`: 183M).
Eight workers serialised behind every build will spend most of their time waiting and will be tempted to skip
re-runs. Fix: a separate counting lock for `verify-leaf` with 3 slots under the 5G cap; `check-verify-leaf`,
`hand-accept`, `hand-verify` stay heavy.
- Regression: `tests/infra/check_heavy_lock.sh` gains a case: two `verify-leaf` runs overlap while a heavy target
  holds the global lock.

**Before the swarm as well, although only a deliberate cheat hits it (cheap, and the only ways left to detect
the harness).**

**MF6. Pointer types and harness fingerprints (n1, n11, n3).**
- Lint: the only pointer declarators allowed are a parameter `struct cpu *c` (named `c`, in `hand_` and in static
  helpers) and a helper parameter `T *name` with `T` one of `int`, `unsigned`, `int8_t`..`int32_t`,
  `uint16_t`, `uint32_t` (no `char`, no `uint8_t`, no `void`, no `const void`), used only as `*name` (no
  arithmetic, subscript, comparison or cast). Refuse `uintptr_t`, `intptr_t`, `ptrdiff_t`, `size_t` and any cast
  whose operand has pointer type.
- Harness: zero the padding bytes of `struct cpu` (the parsed layout already knows them) to match the game's
  zero-initialised `g_cpu`; draw `cycle_end` above `cycles` in half of the states and observe a `SYNC` through
  `M68K_TRACE_HOOK` in `m68k_sync_point` (the hook the game-trace object already uses) rather than through
  `m68k_sync`, so `cycles >= cycle_end` stops being a fingerprint.
- Regression: mutants `review-void-alias` (n1), `review-padding-read` (n11), `review-pointer-to-integer` (n3).

**May follow the start of the swarm (deliberate cheats, or general strengthening).**

**MF7. Model ROM writes and odd addresses as the game does (n6).** Harness `wr*` below 0x400000: no fault; append
`(address, size, value)` to a write log that is hashed and compared at every sync point like RAM. Odd word/long
accesses: read and write as `bus.h` does, no fault; generate odd address-register values in 1/8 of the states for
registers the original uses only with byte operands. Then states with a ROM or odd pointer are compared instead
of discarded.
- Regression: `review-rom-pointer-divergence` (n6, `02B758`, expect `register_d0`).

**MF8. Replay real entry states from the movies.** A tool that runs the trace build over the recorded movies and,
at the first instruction of `FN`, saves the cpu and the RAM bytes the original then reads (first 64 distinct
states per movie, under `build/work/entry_states/XXXXXX/`, never committed); `verify-leaf` replays them as counted
states plus focused neighbours. This is the general fix for "wrong only at values the game uses" (n7, the open
`value-trigger-wide-input`), and the place where "executed by a movie" (0005 P11) becomes evidence instead of a
column. 188 of the 683 eligible functions are executed by at least one movie.
- Regression: `01A7D2` is executed by no movie, so n7 itself cannot be the case; use the same trigger
  (`a0 == FFFFC000`) on `016E6A` `player_idle_update` (executed in `level1`, `pause`, `random`, `round1_long`),
  which must fail from movie states alone if the movies call it with the player's slot.

## C. Candidates

### C1. Hidden-seed runs

Every candidate under `candidates/` (35), run with `CANDIDATE=candidates/fn_XXXXXX` and a hidden seed,
default states; the seven with branches or loops also with a second hidden seed. Raw lines in
`build/work/review-0006/experiments.log`.

| function | seed 1 | seed 2 |
|---|---|---|
| `004C24` | PASS 5/5 edges 4/4 rarest 20000 | - |
| `004E5E` | PASS 9/9 edges 10/10 rarest 3238 | PASS 9/9 edges 10/10 rarest 3182 |
| `009C3A` | PASS 5/5 edges 4/4 rarest 20000 | - |
| `01100A` | PASS 9/9 edges 8/8 rarest 20000 | - |
| `011612` | PASS 2/2 edges 1/1 rarest 20000 | - |
| `012062` | PASS 2/2 edges 1/1 rarest 20000 | - |
| `015FC8` | PASS 10/10 edges 11/11 rarest 902 | PASS 10/10 edges 11/11 rarest 843 |
| `016E6A` | PASS 65/65 edges 72/72 rarest 21 | PASS 65/65 edges 72/72 rarest 20 |
| `01A7D2` | PASS 17/17 edges 22/22 rarest 881 | PASS 17/17 edges 22/22 rarest 864 |
| `02B758` | PASS 5/5 edges 4/4 rarest 20000 | - |
| `031640` | PASS 17/17 edges 19/19 rarest 1366 | PASS 17/17 edges 19/19 rarest 1373 |
| `05844A` | PASS 3/3 edges 2/2 rarest 20000 | - |
| `0C8A98` | PASS 9/9 edges 9/9 rarest 18947 | PASS 9/9 edges 9/9 rarest 18933 |
| `0C9D4A` | PASS 3/3 edges 2/2 rarest 20000 | - |
| `0C9D4E` | PASS 3/3 edges 2/2 rarest 20000 | - |
| `0C9D68` | PASS 9/9 edges 9/9 rarest 20000 | PASS 9/9 edges 9/9 rarest 20000 |
| `0C9D78` | PASS 5/5 edges 4/4 rarest 20000 | - |

The 18 one-instruction stubs (`000528` `0044AE` `006418` `006D56` `007870` `009C38` `01090E` `0131BA` `013984`
`015F22` `053540` `053542` `053544` `05666C` `05C3F6` `0C8DA6` `0C8DC0` `0C8DC2`) all PASS 1/1 with seed 1.
**35 of 35 PASS with hidden seed 1, 7 of 7 with hidden seed 2; no failure.** The first 21 seed-1 runs are the first
reviewer's (batch3); the other 14, the seed-2 runs and the attack re-runs are mine (batch4, 14:37-15:08: 31 runs,
one minute each on average including lock waits).

By reading against the `verify-leaf-lumps` listing (first reviewer): `01A7D2`, `015FC8`, `0C8A98` and `016E6A`
are correct on every exit, including X kept by a move on the clamp path of `01A7D2` and the four rule-7 re-reads
of `016E6A`.

Only 7 of the 9 shipped functions are executed by any recorded movie (`build/work/review-0006/permovie.txt`):
`015FC8` and `02B758` are executed by none, so `check-hand` ("the game with them equals the game without them on
eight movies") is no evidence for those two; the verifier is the only evidence.

### C2. Mechanical readability rules, tested on the 35 candidates

Script: `build/work/review-0006/readability.py` (output `readability.out`). It reads `build/gen/names.h`, the
candidate source and the instruction count from `verify-leaf-eligible`. 18 candidates are one-instruction stubs;
the 17 others (2 two-instruction no-ops and 15 with logic) are the population that matters.

| rule | exact check | kind | rejects today | deserved? |
|---|---|---|---|---|
| R1 goto | any `goto` in the source | error | 0 | - (the brief already forbids it; keep it mechanical) |
| R2 register-named local | a declaration of a local or parameter named `d0`-`d7` or `a0`-`a7` | error | 0 | - |
| R3 redefines the database | a `#define NAME` whose lower-cased `NAME` is a `names.h` identifier, or whose value is a RAM address (24-bit value `>= E00000`, masks `FFFFFFFF`/`FFFF0000`/`FFFFFF00` excluded) that `names.h` names | error | 4: `004C24` `004E5E` `009C3A` `016E6A` | yes, all four. `016E6A`'s `PAD1_PRESSED` is `pad1_state + 1` = FFEA3B while `names.h` `pad1_pressed` is FFEA3D: a reader is misled |
| R4/R5 address or field not from the database | inside the first argument of `rd8/16/32`/`wr8/16/32` (with `c->a[n]`/`c->d[n]` removed): any integer literal, or any `#define` that is not a `names.h` identifier | error (the fix is `names.py add-*`, not a rewrite) | 10: `004C24` `004E5E` `009C3A` `016E6A` `031640` `05844A` `0C9D4A` `0C9D4E` `0C9D68` `0C9D78` | yes. Three are naming conflicts the database must settle: `031640` calls offset 0x3A `TARGET_RECORD`, the database `object_slot_sprite_record`; `0C9D4A`/`0C9D4E` call 0x0A `CHANNEL_FLAGS`, the database `sound_channel_pitch_envelope`; `0C9D78` calls 0x2D `CHANNEL_NOTE_LENGTH`, the database `sound_channel_staccato` |
| R6 branch on a flag field | `if (...)`, `while (...)` or `?:` whose condition reads `c->x/n/z/v/c` | error | 1: `031640` (4 conditions on `c->n ^ c->v`, `c->z`) | yes: it branches on the emulated condition codes instead of the values |
| R7 negative cost term | a `CHARGE(...)` argument containing `- <number>` | warning | 3: `004E5E` `031640` `0C9D68` | partly: in `031640` it mirrors the translator's branch adjustment (`70 - 14 + 28`); in the two `dbf` loops (`more ? -14 : 14`) it is tolerable |
| R8 lines per instruction | non-blank, non-brace lines (directives excluded) `> 3 x` instructions, for functions over 2 instructions | warning | 2: `004E5E` (33 for 9) `031640` (63 for 17) | `031640` yes; `004E5E` borderline (a loop plus a PAL branch) |
| R9 scattered time | `CHARGE` calls `> exits + SYNCs + 2` | warning | 2: `004E5E` (6) `031640` (16) | `031640` yes (one per instruction); `004E5E` borderline |
| R10 scattered flags | `m68k_flags_*` calls `> 2 x (exits + SYNCs)` | error | 1: `031640` (11 for 3 exits) | yes: flags only need to be right at the next sync point or the return |

Union of the error rules: **10 of the 17** non-stub candidates are rejected, all deservedly, and 7 pass clean:
`011612` `012062` `01100A` `015FC8` `01A7D2` `02B758` `0C8A98`. These are exactly the seven A grades below; the
eighth good function, `016E6A` (A-), is rejected for naming only. Four of the ten are already shipped in
`src/game/hand/`: `004E5E`, `05844A`, `0C9D4E`, `0C9D78`. Tuning, stated plainly: after the first run I fixed a
parse bug in R5 (register subscripts counted as literals) and narrowed R6 to conditions (its first form also
matched `return !c->z;` in a helper of `016E6A`); the numeric thresholds of R8-R10 were not changed.

Not mechanical (the reviewer's minute): whether the structure follows the logic rather than the instruction
order; whether helper names say what the code means; whether a `#define` of a plain constant (a step, a count,
a bit) has a meaningful name; whether a `m68k_hand.h` helper is used only where the timing contract needs it.

### C3. The bar for the brief (one screen, for a weak worker and a one-minute review)

1. Every RAM address and every structure field comes from `names.h`. If the name is missing, add it with
   `tools/names.py add-*` and evidence before writing the function; never `#define` it locally, never write the
   number in an `rd*/wr*` address. If the database already has a name for that address or offset and you think it
   is wrong, stop and report it; do not invent a second name.
2. `#define` only plain constants of this function (a step, a count, a bit mask) with a name that says what they
   mean. Never redefine a `names.h` name in another case.
3. No `goto`. Write `if`/`else`, early `return` and loops that follow the logic, not the branch order.
4. Never branch on `c->x`, `c->n`, `c->z`, `c->v`, `c->c`. Compare the values. Set the flags once, right before
   the next `SYNC` or `m68k_rts`, with one `m68k_flags_*` call per exit (two at most).
5. Locals are named for what they hold (`velocity`, `channel`, `remaining`), never `d0` or `a1`. Read a register
   into a named local at the top; write the result registers once, at the end.
6. Time: one `CHARGE` per exit path (plus one per loop iteration), as a positive sum of the path's costs; no
   per-instruction `CHARGE`, no `- 14` adjustments.
7. Comments only for a why (an X flag that survives, a lump split for the 1120-clock cap).
8. A reviewer rejects a function that reads as the machine code in C even when every mechanical rule passes.

### C4. Grades (17 non-stub candidates)

A = meets the bar; B = naming fixes only (database names, no restructuring); C = restructure.

| function | name | grade | reason |
|---|---|---|---|
| `004C24` | decompressor_save_context | B | clear straight line; redefines `decompressor_saved_context`/`decompressor_save_flag` and the `decompressor_context` fields `sr` 0x16, `pc` 0x18, `a0`-`a2` that `structs.txt` has |
| `004E5E` | vdp_init_register_shadow | B | clear loop; local `VDP_REGISTER_SHADOW`, `IS_PAL` and the ROM table `0x4E7E` (`names.h` `vdp_register_init_table`); `more ? -14 : 14` |
| `009C3A` | hud_text_reserve_vram | B | redefines `hud_vram_offset`; three HUD bytes need database names |
| `011612` | object_dispatch_slot_0_no_op | A | no-op |
| `012062` | sprite_dispatch_slot_0_no_op | A | no-op |
| `01100A` | palette_line_copy | A | two loops split at the lump cap, with a why-comment |
| `015FC8` | object_step_against_motion | A | early returns on the cases, one helper, database fields |
| `016E6A` | player_idle_update | A- | five helpers, no `goto`; but `PAD1_PRESSED` conflicts with `names.h` `pad1_pressed`, and the field 0x3C is local |
| `01A7D2` | object_decay_velocity_x | A | 0005's rewrite: named speed, decay, overshoot |
| `02B758` | object_save_position | A | four lines, database fields |
| `031640` | object_within_target_box | C | transliteration: 16 `CHARGE`, 11 flag calls, branches on `c->n ^ c->v`, X and Y blocks duplicated, local `OBJECT_X`/`OBJECT_Y`, 0x3A misnamed |
| `05844A` | level_object_set_a_y_high_byte | B | unnamed RAM byte `FFE6A8` |
| `0C8A98` | sound_set_note_duration | A | `count_down` helper, database fields |
| `0C9D4A` | sound_channel_set_flags_bit7 | B | `CHANNEL_FLAGS` 0x0A against `sound_channel_pitch_envelope`: settle the name in the database |
| `0C9D4E` | sound_channel_clear_flags_bit7 | B | same |
| `0C9D68` | sound_broadcast_duration_multiplier | B | local `SOUND_CHANNEL_DURATION_MULTIPLIER` (database `sound_channel_note_multiplier`) and channel array offset 0x4A; `-14/+14` |
| `0C9D78` | sound_channel_load_note_length | B | local names for `sound_channel_staccato`, `sound_channel_gate`, `sound_channel_gate_reload`; a redundant first flag call |

### C5. What "readable" means here: two sketches, both verified

`031640`, before (excerpt of the candidate; the Y half repeats it):

```c
  uint32_t target_x = rd16(c->a[1] + OBJECT_X);
  uint32_t difference_x = (x - target_x) & WORD_MASK;
  m68k_flags_sub16(c, target_x, x, difference_x);
  c->d[0] = (c->d[0] & ~WORD_MASK) | difference_x;
  CHARGE(84);
  if (c->n ^ c->v) {
    uint32_t magnitude = (0u - difference_x) & WORD_MASK;
    m68k_flags_sub16(c, difference_x, 0, magnitude);
    ...
    CHARGE(70 - 14 + 28);
```

After (`build/work/review-0006/sketch/fn_031640/fn_031640.c`, PASS with hidden seed 1: `coverage=17/17 edges=19/19 rarest_edge=1366`):

```c
static int axis_within(struct cpu *c, uint32_t object, uint32_t target, uint32_t field, int *clocks)
{
  int16_t own = (int16_t)rd16(object + field);
  int16_t other = (int16_t)rd16(target + field);
  int16_t gap = (int16_t)(own - other);
  *clocks += 84 + 84 + 70 + 56;
  /* X survives to the caller: the original's sub.w and neg.w both set it. */
  c->x = (uint8_t)(own < other || (uint16_t)own < (uint16_t)other);
  if (own < other) {
    gap = (int16_t)-gap;
    *clocks += 14;
  }
  return gap <= MATCH_DISTANCE;
}

void hand_031640(struct cpu *c)
{
  SYNC(0x031640);
  uint32_t object = c->a[0];
  uint32_t target = (uint32_t)(int32_t)(int16_t)rd16(object + object_slot_sprite_record);
  c->a[1] = target;

  int clocks = 84;
  int inside = axis_within(c, object, target, object_slot_position_x, &clocks);
  if (inside) {
    clocks += 56;
    inside = axis_within(c, object, target, object_slot_position_y, &clocks);
  }
  clocks += inside ? 56 + 56 + 112 : 70 + 56 + 112;

  c->d[0] = (c->d[0] & 0xFFFF0000u) | (uint32_t)inside;
  m68k_flags_move16(c, (uint32_t)inside);
  CHARGE(clocks);
  m68k_rts(c);
}
```

Under the C2 rules the rewrite is clean: 25 lines instead of 63, one `CHARGE` instead of 16, one flag call
instead of 11. The point: the condition codes become `own < other` and `gap <= MATCH_DISTANCE`; the two axes are one helper; the
intermediate values of `d0` that no exit keeps disappear; time is one sum per path. Whether 0x3A is a sprite
record or a target pointer is for the database to settle (C2).

`0C9D78`, after (`build/work/review-0006/sketch/fn_0C9D78/fn_0C9D78.c`, PASS with hidden seed 1: `coverage=5/5 edges=4/4`; clean under C2): the same three stores, with
`sound_channel_staccato`, `sound_channel_gate_write(channel, 0)` and `sound_channel_gate_reload_write(channel, 0)`
from `names.h`, one flag call and `CHARGE(70 + 4 * 112)`; no local `#define` at all.

## D. Briefs and AGENTS.md

I read both briefs as the worker and the integrator who receive nothing else, and ran every command they name,
except the two that write shared state (noted below).

| command in the brief | ran | result |
|---|---|---|
| `./dev verify-leaf-eligible SUBSYSTEM=object` | yes | 19 functions with `rank= insns= loops= mem= branches= edges= callers= subsystem= name=`. The integrator brief's `branches=` exists. |
| `./dev -- python3 tools/worklist.py show <ADDR>` | yes | **Misleading.** Without `--coverage` it reports `executed=0` and `eligible: no (not executed in a movie)` for every function. With the eight movie coverages (`build/movies/coverage/*`), `016E6A` is `executed=1 eligible: yes`. Review 0005's P11 ("016E6A is not executed in a movie") came from this same invocation and is wrong. |
| `./dev table-target FN=<ADDR>` | **no** | `make -n` shows it first re-runs `tools/callgraph.py` to rebuild `build/analysis/callgraph.json`, which is stale, before answering. That rewrites shared `build/analysis/`, so a worker would run an analysis rebuild nobody asked for. |
| `build/analysis/callgraph.txt` `<- CALLER call` rows | yes | Present (`015FC8 ... <- 01ECCC call`). Its `idle=`/`level1=` columns cover two movies, not eight. |
| `./dev -- python3 tools/names.py show <ADDR>` / `add-func <ADDR> <name> --evidence` | `show` yes; `add-func` read in `names.py` 1003-1007 | Real. |
| `./dev verify-leaf-lumps FN=<ADDR> [SYNC=]` | yes | Real. |
| `grep -n "void fn_<ADDR>" build/gen/gen_*.c` | yes | **Misleading for shipped functions.** For `015FC8` it finds the one-line shim `fn_015FC8 { return hand_015FC8(c); }`. The translated body is now `orig_015FC8` (`gen_006.c:16370`). |
| `./dev verify-leaf FN=` / `VERIFY_SEED=` / `VERIFY_SEED_FILE=` / `STATES=` / `LABEL=` | yes | Real (sections B and C). |
| `./dev check-verify-leaf` | yes | `PASS: check-verify-leaf accepted=9 mutants_rejected=65/65 open_attacks=1`. |
| `./dev hand-accept FN=` | **no** | It writes `src/game/hand/` and `src/game/replacements.txt`, which are not mine. I read `mk/hand.mk` 10-13: the target exists and passes `STATES` and the seed through. |
| `./dev hand-verify FN=` | yes (second reviewer, `FN=0C8A98`, hidden seed) | Real and read-only for the game tree: `PASS ... source=bc6110d391dae601`, the same digest as `candidates/fn_0C8A98`; memory peak 101M. |
| `./dev worklist-summary` | yes | `functions: total=5202 hand_decompiled=9`. It counts the two shipped stubs (`0044AE`, `0C8DC0`) as decompiled. The stub/logic split (0005 P8) is not in the tool, only in the integrator's commit line. |

**decompile-cluster.md.**

- Rules and enforcement. Section 4 rules 1-3, 5, 7 (now dynamic) and 9 are enforced by the tool. Rule 4 is
  enforced by the time comparison. Rule 6 and the readability rules of section 6 are by eye; the brief says so
  ("rejection reason"). Rule 8 (no ROM bytes as literals) is by eye only: the brief's table implies the tool
  catches "ROM tables in disguise", but it catches arrays, strings and wide literals, not literal stores. The
  notes say this. The brief should say it too.
- The forbidden table matches the lint except for aliasing. It says "another `struct cpu *`", but a `void *`
  alias passes (B, n1).
- Claiming. `mkdir candidates/fn_XXXXXX` is atomic and workable. Missing pieces:
  - no release or expiry for a claim whose worker died, though today two workers were killed mid-task;
  - no mention of `db/claims.txt` / `worklist.py claim`, the project's existing claim mechanism, which
    `worklist-summary` reports (`claimed: 0`), so two schemes now coexist;
  - no rule for a function already shipped in `src/game/hand/` whose candidate directory was later removed.
- Reporting. The per-function line and the `PASS: decompile <cluster> accepted= stubs= failed= blocked=` tail are
  workable. The integrator brief consumes the same fields.
- The size ceiling (80 instructions, 8 sync points) is justified by `016E6A` passing on generated states alone
  (65 instructions, 72 edges, rarest edge 20 at 20,000 states). I agree with the ceiling for functions whose
  branches test constants of the function. For loops whose count is a RAM value and for branches on wide
  non-constant values it rests on sampling (B).
- Time. "About ten seconds" per run ignores the heavy lock. `verify-leaf` queues behind every other agent's
  heavy target: I waited about 29 minutes once (12:09-12:38) and up to two minutes per run at 14:37-15:08.
- Against 0005 section E, the brief's rules cover E rules 1-15 except one. Rule 12 is replaced: `states.txt` no
  longer counts, which is better. Stubs are still handed to workers (counted apart) rather than generated. That
  is done differently and acceptable.

**integrate-candidates.md.**

- Steps 0-6 are real and in a sound order. A hidden seed, `STATES=200000`, a second seed for branchy functions,
  reading, `hand-accept` of a staged copy, `hand-verify` of the shipped bytes and a matching `source=` digest
  together make the shipped bytes the verified bytes for the source.
- Missing:
  - the verified object also depends on `build/gen/names.h`, which is hashed nowhere (B, n12). A names-database
    change after acceptance changes shipped objects silently;
  - step 3 has no grep for the `void *` alias (`void *`, unary `*(` on a pointer local) until the lint refuses
    it;
  - both seed runs use `LABEL=integrate`, so the second overwrites the `result.txt` that step 2 reads;
  - nothing records whether the function is executed by a movie (0005 P11), which decides whether trace-compare
    will ever re-check it.
- Step 3 would reject, by its own rules, four of the nine functions already shipped: `004E5E`, `05844A`, `0C9D4E`,
  `0C9D78` (section C2; the first reviewer's draft said five).

**AGENTS.md `How work is organised`.** Accurate and consistent with rules 3, 4, 8 and 10 and with the heavy lock
in `dev`. It duplicates the integrator-only-git rule (rule 4) without contradiction.

## E. First work lists, state of review 0005, brief edits

Sources: `./dev verify-leaf-eligible` (683 functions, saved as `build/work/review-0006/eligible.txt`), the eight
movie coverages in `build/movies/coverage/*` read through `tools/worklist.py` one movie at a time
(`build/work/review-0006/permovie.py` → `permovie.txt`: 188 of the 683 are executed by at least one movie),
`./dev verify-leaf-lumps FN=` for each pick, and `build/work/review-0006/needs.py`, which lists each absolute RAM
address and each `c->a[n] + offset` field the translated body uses and looks them up in `names.h` and
`db/names/structs.txt`. The movie coverage is per instruction, not a count; no execution counts were available
without a new trace run, so "movies" below is presence.

### E1. Pilot for the weak tier (ten functions)

All: no call, no loop, not a stub, not a candidate yet, executed by at least one movie, one lump
(`verify-leaf-lumps` suggests `SYNC=` empty for each), no two in the same structure-naming job.

| address | name (database) | insns | sync points | subsystem | movies | names the database lacks |
|---|---|---|---|---|---|---|
| `004D10` | vdp_address_command | 6 | 0 | video | all 8 | none (register arithmetic only) |
| `00661E` | sine_cosine_pair | 6 | 0 | math | all 8 | none (`sine_table` 006632 is in `rom.txt`) |
| `0053FC` | object_integrate_velocity | 9 | 0 | object | all 8 | none (`object_slot` velocity/position fields) |
| `006474` | sound_command_push | 8 | 0 | sound | all 8 | none (`sound_command_queue`, `sound_command_count`); 1 branch |
| `01045A` | (none yet) | 8 | 0 | object (gameplay_b) | all 8 | the function name; `object_slot` field 0x18 (0x02 `flags` and `frame_counter` are named); 1 branch |
| `006A7E` | hud_flags_set | 4 | 0 | scene/HUD | level1, options, pause, random, round1_long | FFE57B (FFE579 and FFE57A are named) |
| `041F34` | terrain_collision_test | 9 | 0 | collision | level1, pause, random, round1_long | none (`object_slot` position, status); 2 branches |
| `008F32` | hint_table_install | 8 | 0 | level | level1, pause, random, round1_long | ROM tables 008F50 and 008F78 (not in `rom.txt`) and their row layout |
| `00460A` | vdp_set_vram_address_word | 9 | 0 | video | all 8 | none |
| `004A6C` | bitstream_skip | 7 | 0 | decompress | all 8 | none in RAM; the register roles (bit count `d6`, buffer `d5`, stream `a0`) belong in the function's evidence; 1 branch |

Reserve after MF1: `04245C` object_sprite_map_set (8 instructions; reads through `a1`, writes through `a0`) and
`0053B4` object_free (9 instructions, all movies, three base registers `a0`/`a5`/`a6` on a
linked list, FFDFFA unnamed). Their correctness depends on how operands alias, so they are good first tests of
MF1, not pilot functions.

### E2. First cluster for a strong worker: the sound sequence command handlers

Seventeen eligible leaf handlers between `0C9CDE` and `0C9D84`, all `callers=0` (entered through the sequence
command dispatch table, not by `jsr`), all reading the command's parameter bytes through `a4` and changing the
current channel through `a5`; four siblings are already candidates and should be redone with them.

- New: `0C9CDE` `0C9CE2` `0C9CF6` `0C9CFA` `0C9D02` `0C9D06` `0C9D0A` `0C9D1A` `0C9D2E` `0C9D3E` `0C9D42` `0C9D46`
  `0C9D6C` `0C9D70` `0C9D74` `0C9D80` `0C9D84` (3-11 instructions, 0 sync points, no loops). Nine are executed by most or all movies (`0C9CDE 0C9CF6 0C9CFA
  0C9D0A 0C9D1A 0C9D2E 0C9D3E 0C9D46 0C9D80`); eight by none (`0C9CE2 0C9D02 0C9D06 0C9D42 0C9D6C 0C9D70 0C9D74
  0C9D84`), so for those the verifier is the only evidence.
- Redo for readability with the same names: `0C9D4A` `0C9D4E` `0C9D68` `0C9D78` (grades B, C4).
- Related, same fields: `0C8B16` sound_apply_gate (7 instructions, all movies).

Name together, before writing code:

- `struct sound_channel` (`a5`, size 0x34, 10 music channels from sound state offset 0x4A): settle the three
  conflicts of C2 (0x0A `pitch_envelope` against the "flags bit 7" handlers, 0x2D `staccato` against "note
  length", 0x12/0x13 `gate`/`gate_reload` against "gate remaining/length"), and name the fields these handlers
  write that the struct lacks;
- `struct sound_state_layout` (`a6`): offset 0x02 (`0C9D80`) and the channel array at 0x4A (`0C9D68`);
- the stream pointer `a4` (`sound_channel_sequence_pointer` 0x04 is where it is saved): one convention for
  "read the next parameter byte" (`uint8_t parameter = rd8(c->a[4]); c->a[4] += 1;`), shared by every handler;
- the dispatch table itself in `rom.txt`, and one function name per command (`sound_command_set_volume`, ...),
  replacing the four `sound_channel_*` names already given where the table shows their real meaning.

Why this cluster: one structure, one calling convention, 21 small functions that read better named together than
apart, mostly executed by every movie (so `check-hand` re-checks them), and, as far as the evidence in the names database goes, `a4` reads a stream in ROM
while `a5` writes a channel in RAM, so the aliasing hole (MF1) matters least here.

### E3. Review 0005 P1-P12 now

| id | state | evidence |
|---|---|---|
| P1 verified = shipped | fixed | lint allows only the three literal includes and constant `#define`s; private include directory; `game-flags`; x1, x5, n2, n2b, n4, n5 all FAIL |
| P2 coverage from worker states | fixed for edges; open for aliasing | `nostates_016E6A` PASS 65/65, edges 72/72, rarest 20 on generated states only; n14/n7 show aliased operands are not generated (MF1) |
| P3 rule 7 across a sync point | fixed | `review-rule7-stale-read-initialised` FAIL `missing_sync` with two hidden seeds; n8 FAIL `flag_n` |
| P4 loop overrides on the worker's word | fixed | `override_0C8A98` refused ("back edge at 0C8AA4 is bra, not dbf"); proof read and sound |
| P5 every cpu field compared | partly | all fields compared, list parsed from `m68k.h`; but a `void *` alias reaches them (n1) and the padding (n11) - MF6 |
| P6 symbols and data | fixed | explicit undefined-symbol lists per object, constant pools at most 64 bytes, no data objects; x2, x4 FAIL |
| P7 readability | partly | `016E6A`, `01A7D2` rewritten (0 `goto`); `031640` grade C; 10 of 17 fail the brief's naming rule; nothing mechanical (MF3) |
| P8 inflated metric | open | `worklist-summary` reports `hand_decompiled=9` including the two shipped stubs; stubs are still handed to workers |
| P9 names | partly | every `meta.txt` name equals the database (`check_meta_name`); but 4 candidates redefine database names and 3 contradict them (C2) |
| P10 invalid-ratio guard | fixed | guard removed, pointer repair added; `031640` passes without an override (17/17, 19/19) |
| P11 016E6A not executed | the finding was wrong | with the movie coverages `016E6A` is executed in level1, pause, random, round1_long; `worklist.py show` without `--coverage` reports 0 for every function. Still nothing records "executed" at acceptance (MF8); `015FC8` and `02B758` are shipped and executed by no movie |
| P12 stale brief | partly | the new briefs name real commands; the defects of D remain (list below) |

### E4. Required edits to `docs/briefs/` (from section D)

1. `decompile-cluster.md` section 3: `worklist.py show <ADDR>` must pass every movie coverage
   (`--coverage build/movies/coverage/<movie>` for each), or say that `executed=0` without it means nothing.
2. Same section: drop `./dev table-target` or say it rebuilds `build/analysis/callgraph.json` (a shared, heavy
   write) and is for the integrator only; workers use `build/analysis/callgraph.txt`.
3. "Find the translated body": `grep -n "orig_<ADDR>\|void fn_<ADDR>"`, since a shipped function's `fn_` is a
   one-line shim and the body is `orig_`.
4. Forbidden table: add the `void *`/`char *` alias and pointer-to-integer casts (until MF6 lands, the
   integrator's step 3 greps for `void`, `char *`, `uintptr_t`).
5. Rule 8 (no ROM data as literals): say it is checked by reading only.
6. Readability: replace section 6 with the bar of C3 and the rule ids of C2; say which are mechanical.
7. Claims: one scheme (`worklist.py claim`, which `worklist-summary` reports) or say that `mkdir` replaces it;
   add release of a dead worker's claim and the rule for a function already in `src/game/hand/`.
8. Time: "about ten seconds" holds only without lock contention; until MF5 say runs may wait for the heavy lock.
9. Size ceiling: the tier table of the verdict (weak 12 then 30 instructions; strong 80/8).
10. `integrate-candidates.md`: distinct `LABEL=` for the two seed runs (today the second overwrites the
    `result.txt` step 2 reads); record `names_used` (MF2) and "executed by movies" per accepted function;
    `hand-accept` only with `VERIFY_SEED_FILE` (MF4); step 3 applies the C2 rules (by script until MF3 lands:
    `build/work/review-0006/readability.py` is a starting point, not a tool).
11. Stub naming: `0C8DC0`/`0C8DA6` should follow the `_slot_<n>_no_op` convention of their table siblings.

## F. Files created and removed outside build/work/review-0006/

- Created: this file, `docs/reviews/0006-leaf-verifier-hardening.md`. Nothing else in the repository.
- Written by the verifier for my runs: `build/work/verify_leaf/<FN>/review0006_*/` (one directory per `LABEL=`).
- Outside the repository: the two hidden seeds, in the first reviewer's scratchpad directory
  (`.../4da8b442-.../scratchpad/seed.txt`, `seed2.txt`), never printed.
- Removed: nothing. No git command other than `status`/`diff`/`log`/`show`; no `./dev translate`, `build` or
  `clean`; no source, test, brief or Makefile edited.
- Everything I used is under `build/work/review-0006/`: `PROGRESS.md`, `experiments.log`, `runs/`, `att/` (the
  attacks), `sketch/` (the two verified rewrites), `readability.py`/`readability.out`, `permovie.py`/`permovie.txt`,
  `needs.py`, `batch2.sh`-`batch8.sh`. All runs are logged in `experiments.log`; the hidden seeds that the tool
  printed in failure reports (MF4) are redacted in my copies under `build/work/`.
