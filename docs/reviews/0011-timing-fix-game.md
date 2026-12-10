# Review 0011: timing fix, game side

Reviewer: Claude Opus 5.5, a fresh agent that had no part in the work. Under review: the uncommitted
delivery in worktree `t3-e52a2b4f-…` (base e21f369 + the timing-lead diagnosis patch). I read
`build/work/timing-fix/DELIVERY-game.md`, `BOARD.md`, `PROGRESS-game.md`, the three patches
(`timing-fix-game.patch`, `timing-fix-outside-brief.patch`, `timing-fix-game-docs.patch`),
`docs/notes/timing_lead.md`, `docs/hw/timing_spec_2.md` (sections 0-3) and `docs/DESIGN.md` sections 5-6.
I also read the files the patches touch as they stand in the tree. I read the reference emulator's 68000 core
(`$GPGX_SRC/core/m68k`: the divide/multiply cost helpers, the refresh skip, the run loop, interrupt entry and
the SR write) to check the specification. This file states rules and numbers only, no source. I made no git
writes and wrote no file except this one. My scripts and outputs are in `build/work/review-0011/`.

The author changed the tree during the review: from 10:16 it un-shipped five hand-written functions and
added `-include` of the `.d` files to `mk/game.mk` (orchestrator decisions). Where a result depends on
that, I say which state I measured.

## Verdict

**ADOPT WITH CHANGES.**

The 68000 rules are right. Every cost change in the translator's table belongs to a rule of the specification,
and every form a rule names changed. The data-dependent helpers agree with an independent model on every
operand I tried, and the specification agrees with the reference for these rules. The refresh and
interrupt-entry changes are correct at every boundary I checked, and time never moves backwards. The two
expectation changes outside the author's files encode specification rules. The idle explanation holds.

The change can land under the coordinator's conditions A and B. **Condition C does not hold as stated.**
`check-timing-lead` reads zero on level1's 710 polls with the ten functions shipped, but eight of those ten
never execute in the frames the polls cover. Past frame 416 of level1 the reference already charges refreshes
on deferred addresses of three of them. Before anyone relies on "the ten are safe", fix MF1. Also fix MF2 (the
web build) before or at integration.

## Must fix

**MF1. Zero on level1's 710 polls does not show that the ten remaining hand functions are refresh-safe. Three of
them take reference refreshes on deferred addresses later in level1.** (Condition C, section C below.)

The polls end at frame 414. In the reference trace of level1 frames 0-415 (`build/work/timing-lead/check/ref.npz`),
only `fn_0044AE` (49 calls) and `fn_0C8DC0` (932 calls) of the ten ever start. Both are one instruction long
and have no deferred address. The other eight (`fn_006A7E`, `fn_008F32`, `fn_015FC8`, `fn_02B758`,
`fn_041F34`, `fn_05844A`, `fn_0C9D4E`, `fn_0C9D78`) are never called there. So "710/710 zero" holds
vacuously for them.

The author's longer reference traces show refreshes charged on deferred addresses of the ten
(`build/work/review-0011/ref_refresh_on_deferred.py`):

| trace | function | calls | refreshes on deferred addresses | first |
|---|---|---|---|---|
| level1 0-1749 (`tl-1750/ref.npz`) | fn_008F32 | 1 | 1 | frame 1746 |
| | fn_041F34 | 1 | 1 | frame 1749 |
| | fn_0C9D78 | 2 | 2 | frame 1198 |
| options 0-1499 (`tl-options-nodefer/ref.npz`) | fn_0C9D78 | 6 | 2 | frame 1198 |

The same script reproduces the author's attribution for the five (section C), so the method is sound. If the
refresh phase were uniform, the expected number of hits per call is the time from the entry to the last
deferred instruction start, divided by 896. For `fn_041F34` that is 868/896, about 0.97 per call
(`terrain_collision_test`, which gameplay calls many times a frame from frame 1749 on). Each hit re-bases the
game's refresh grid against the reference, which is the same mechanism that produced the 35 non-zero polls.

Required, one of:
- un-ship every replacement with a non-empty deferred set (keep only `fn_0044AE` and `fn_0C8DC0`);
- make deferred addresses refresh-exact: the replacement tests the refresh at each original instruction
  start, as it now does for the skip, and the verifier checks it through the compared `refresh_deadline`;
- or record the deviation as accepted, with a check that measures it on every movie (section C, last
  paragraph), not on level1's first 416 frames.

**MF2. The web build has the same stale-object defect that the author found in the game build, and the
`struct cpu` layout changed.**

`mk/web.mk:48-54`: web objects depend on `gen/%.c gen.h` or `GAME_HDRS`, and the `-MMD` files are never
included. `GAME_HDRS` does cover `src/platform/m68k.h` for the platform and hand objects. But a translated
`gen_NNN.c` that the translator rewrites byte for byte the same keeps its object. That object writes `insn_pc`
at the old offset, which is now `refresh_deadline`. That is exactly the failure behind DELIVERY 11.3 (level1
frame 1747, +14 per instruction).

Required: the integrator rebuilds the web objects from clean after applying. The owner of `mk/web.mk`
adds the same `-include` of the `.d` files that `mk/game.mk:308-312` now has.

The rig is not affected. `oracle/rig.mk:17` platform objects carry no header dependency, but `bus.c`, `io.c`,
`run.c`, `vdp_io.c`, `vdp_render.c` and `backend_headless.c` touch only `g_cpu.cycles`, `.pc`, `.d` and `.a`,
all before the inserted field. `sched.c` changed and is rebuilt; `main.o` lists `m68k.h`. The verifier harness
checks the layout itself (`tests/verify_leaf/harness.c:1668`).

## Should fix

- **S1. `docs/DESIGN.md` now contradicts the code (owner of DESIGN.md).**
  - Line 84: the `m68k_sync` pseudo-code has no `m68k_refresh` after the interrupt test.
  - Line 85: interrupt entry "adds 44 CPU cycles (308 master clocks)".
  - Line 113: "The cost of an instruction depends only on its first opcode word" and "308 on both sides".
  - Line 109: "the platform's refresh event": the refresh is no longer a scheduler event.

  `docs/hw/timing_spec_2.md:585` ("`sched.c` already implements this rule") is stale too: the rule now lives
  in `m68k_refresh` (`src/platform/m68k.h:61`). The author listed lines 85 and 113 in DELIVERY.
- **S2. The 2.8 list in the docs patch is wrong in four places** (`timing-fix-game-docs.patch`, section 11
  bullet "Instruction costs", lines 13-19 of the patch):
  - "`BTST` on Dn: +2". The changed form is `BTST Dn,#imm`, an invalid immediate destination, 8 -> 10.
    `BTST` on a Dn destination did not change.
  - "`ADD/SUB.L` with a register or immediate source: +2". `.L #imm,Dn` stayed 16. `AND.L/OR.L Dn,Dn` (+2) are
    missing.
  - "`ADDQ/SUBQ #,An`: 8". Only `ADDQ.W` changed (4 -> 8). `SUBQ.W An` was already 8.
  - The static `BCHG/BSET/BCLR #n,Dn` decrease (12/14 -> 10/12) is not listed.

  The table in section C of this review (item 1) is the complete list.
- **S3. One extra sync per refresh.** `m68k_refresh` (`m68k.h:61-66`) moves the deadline but leaves
  `cycle_end` at the old deadline, so the next `INSN` syncs once more only to recompute `cycle_end`.
  `m68k_refresh_skip` (`m68k.h:71-76`) does the same. This is harmless to timing: the extra `hw_sync` finds no
  event, and an unaccepted interrupt cannot be waiting there, because a mask change accepts inside the SR
  write. The author measured no slowdown (level1 3600 frames, base 10.12/10.29/10.57 s, fix
  9.92/9.83/10.15 s). Lowering `cycle_end` to the new deadline when it is earlier would remove the extra sync.
- **S4. `EV_REFRESH` is dead in `hw_sync`.** `sched.c:174` asks `earliest_event` `WITHOUT_REFRESH`, so the
  `case EV_REFRESH:` at `sched.c:184` cannot occur. `earliest_event` reads `g_cpu.refresh_deadline`
  (`sched.c:63`) while `hw_sync` works on `c`. Both are `&g_cpu` today. Passing `c` would keep the two
  consistent.
- **S5. The verifier fixture's off-by-one blind spot depends on the state count.** The harness places the
  deadline `cycles + ((cycles >> 8) & 0xFFF)` (`tests/verify_leaf/harness.c:739`). An `X` that is wrong by
  `e` mclk is caught with probability about `e/4096` per state:
  - `e = 1`: about 39% at 2000 states; at the 200000 states of `hand-accept`, `1 - e^-49`.
  - `e = 7` (one cycle, the smallest error a cycle-count mistake makes): 97% at 2000 states.

  That is adequate for acceptance (`hand-accept` runs 200000 states). It is not adequate for a 2000-state
  regression run of a near-miss. Not a weakening: before the change, the field did not exist (section B).

## A. The idle movie (held configuration, 2624 -> 2597): CONFIRMED

Method: I ran three binaries myself on `movies/idle.txt`, 3000 frames, `--frame-every 1`, output
`build/work/review-0011/idle/` (frames deleted after the measurement, hashes kept):
- old: `build/work/timing-fix/baseline/ristar-headless` (base e21f369 + diagnosis patch, the old timing), held;
- new: `build/work/review-0011/fix0914-ristar-headless`, my read-only copy of the 09:14 fix build (15
  functions shipped), held and sound;
- reference: `build/oracle/refemu`.

My reference hashes equal the stored `build/check-ref-pictures/idle/ref/hashes.txt` on every frame. The
author's later 10-function build gives the same held hashes as the 09:14 build on all 3000 frames
(`build/work/timing-fix/idle-evidence/new-held` vs the stored `game-held`), so the result holds for both
states of the tree. Scripts: `idle_analysis.py`, `idle_pictures.py`.

**(1) First difference.**

| run | equal to the reference | first differing frame |
|---|---|---|
| old, held | 2624/3000 | 413 (the lag frame, fixed by this change), then 2576 |
| new, held | 2597/3000 | 2576 |

Old and new produce the same picture at every frame 2574-2582. Both differ from the reference first at 2576,
by the same 43 pixels (box x 36-241, y 14-193). At 2576-2578 both builds show the reference's frames 2577,
2578 and 2579, so both drop out of step at the same frame. Old and new first differ from each other after 413
at frame 2583.

The held configuration has no counterpart in the reference: work RAM already differs from the reference's at
frame 168 (old) and 255 (new). So this is a held-configuration divergence that both builds share, not one the
fix introduced.

**(2) The 30 frames old matches and new does not.** Old-only equal frames: 2863, 2865, …, 2919 (every
second frame, 29 frames) and 2924. New-only equal frames: 413, 2944, 2945. So 2624 - 30 + 3 = 2597.

Framebuffer hashes, frames 2850-2949, one letter per distinct picture:

```
ref       ABCDEFGHIJKLMNONPNQNRNSNTNUNVNWNXNYNZNaNbNcNdNeNfNgNhNiNjNkNhNiNjNkNhNiNlmNNNNNNNNNNNNNNNNNNNNNNnopq
old-held  CDEFGHIJKLMNONPNQNRNSNTNUNVNWNXNYNZNaNbNcNdNeNfNgNhNiNjNkNhNiNjNkNhNiNlmNNNNNNNNNNNNNNNNNNNNNNrstuvw
new-held  xABCDEFGHIJKLMNONPNQNRNSNTNUNVNWNXNYNZNaNbNcNdNeNfNgNhNiNjNkNhNiNjNkNhNiNlmNNNNNNNNNNNNNNNNNNNNNNyz{
```

From 2863 the reference alternates every frame between one fixed picture (`N`) and a frame with a small
moving object (`P`, `Q`, `R`, …). Old shows the reference's sequence two frames early, so its `N` frames fall
on the reference's `N` frames: an equal frame every second frame. New shows it one frame late, so its `N`
frames fall on the reference's object frames: no matches. The offset counts over 2576-2924 agree: old best at
+2 (98 equal), new at -1 (86 equal), and offset 0 gives 30 (old) and 0 (new).

What differs in the picture at those frames is only the small object, a few pixels wide, moving down the
screen:
- 2864: old 22 pixels (box x 156-162, y 38-46), new 13 pixels (y 38-44);
- 2900: old 24 pixels (y 81-90), new 13 pixels (y 81-87).

At 2600 both builds differ from the reference by 43165 pixels (a scene change one frame off), identically. This
is the author's "two-frame animation matched by a one-phase coincidence": confirmed.

**(3) The same frames in the sound configuration.** New, sound: 3000/3000 equal, every frame 2570-2999
included, offset 0 gives 349/349 over 2576-2924.

## B. The two expectation changes outside the author's files

**B1. `tests/translate/run_tests.py` `irq-inside-move-to-sr`, 420 -> 462: CONFIRMED (rule-derived).**

Derivation from the specification alone:
- The harness starts at `cycles = 0` (`cpu_start`, `run_tests.py:213`), with `refresh_deadline = 1 << 60`, so
  no refresh is due (`R = 0`).
- Level 4 is pending with mask 7. `move.w #$2300,sr` (0x46FC) at S = 0 installs mask 3 and accepts level 4
  inside the instruction (spec 1.3, case 2).
- The phase is taken from S + R = 0: phase 0. Entry = 50 cycles = 350 mclk, the same for level 4 as for
  level 6 (1.2, 1.6).
- `move #imm,sr` costs 12 + 4 (EA) = 16 cycles = 112 mclk (1.3: "16 CPU cycles = 112 mclk").
- The handler's first instruction (the status read at 0x300) starts at S + C + entry + refresh =
  0 + 112 + 350 + 0 = **462**. Accesses see the instruction's start (spec 0), so `io_read_at[0]` = 462.

The added `refresh_deadline = 1 << 60` mirrors the existing `cycle_end = 1 << 60`. Without it, the zeroed
field would make a refresh due at every sync.

**B2. `tools/verify_leaf.py` allow-list + `tests/verify_leaf/harness.c` deadline placement:
CONFIRMED, with S5.**

- The rule: spec 3.8. After a MOVEM.L (X = 56 × registers), a register-count shift with count != 0
  (X = 14 × count), a non-overflow DIVU or any non-zero-divisor DIVS, if `S + R + X >= deadline` the deadline
  moves by 896.
- A hand-written replacement of such an instruction must reproduce that, or `refresh_deadline` (a compared
  `FIELD_OTHER` field, generated from the struct layout) differs from the translated original's. The call
  `m68k_refresh_skip` is therefore required, and admitting it in `ALLOWED_M68K` (`verify_leaf.py:84`) is the
  minimum.
- The placement `cycles + [0, 4095]` keeps the deadline at or after the start, as at any synced instruction
  in the game (the refresh test there leaves `deadline > S`). The threshold `S + offset + X` lies inside the
  window for every X up to about 4000 mclk.
- So a missing call fires on the original side with probability `(offset + X)/4096` per state. An `X` wrong by
  `e` diverges with probability `e/4096` (see S5).
- A correct replacement cannot fail. Neither side's harness sync charges a refresh (the original side's
  `INSN` does not call `m68k_sync`, and the candidate's `m68k_sync` stub only logs), so both see the same
  counter. The values are deterministic functions of the state.
- It weakens nothing. The field is new, and the old harness had no deadline to place. The other fields' random
  stream is unchanged (the deadline reuses bits of `cycles`, no new draw).
- Counts: the author's final log ends `PASS: check-verify-leaf accepted=14 mutants_rejected=74/74
  open_attacks=1`. The tree at HEAD has exactly 14 accepted fixtures, and 74 is the full mutant set: unchanged.

## C. The 35 non-zero polls and the ten remaining functions

**The 35 polls come from the five: CONFIRMED.**

In the reference trace of level1 frames 0-415, the refreshes that land on deferred addresses are:

| function | refreshes | first |
|---|---|---|
| fn_0C8A98 | 12 | frame 227 |
| fn_004E5E | 7 | frame 159 (004E6A) |
| fn_01045A | 6 | frame 394 |
| fn_00661E | 4 | frame 348 |
| fn_004D10 | 1 | frame 215 |

That is 30, exactly the author's table, and none falls on any of the ten. With the five un-shipped and the
ten shipped, `check-timing-lead` reads `polls=710 … nonzero=0`: the author's `tl-ten.log`, and my re-run
in "What I checked". So un-shipping exactly those five makes level1's 710 polls zero.

**The ten are safe: NOT CONFIRMED.** A replacement is refresh-neutral only if no reference refresh can fall on
one of its deferred addresses on any execution. "Skipping it there changes no later time" is false in general:
the game charges the 14 at the next sync and re-bases the deadline to that sync's time plus 896. The two
refresh grids then differ by the gap until an instruction start re-aligns them, and that shows as ±14 leads
until then. That is what produced the 35 polls.

Only `fn_0044AE` and `fn_0C8DC0` (one instruction, empty deferred set) are neutral by construction. The other
eight are not: MF1 lists the hits already seen in level1 past frame 416 and in options. The 710 polls only
cover functions that run before frame 415.

An adequate check is either structural (an empty deferred set, or refresh-exact replacements checked by the
verifier, MF1) or empirical over everything: count the reference's refreshes on deferred addresses per function
over every default and long movie in both configurations, and fail on any. `ref_refresh_on_deferred.py` does
this from the reference trace `tl_collect.py` already writes, so it costs one reference trace per movie and no
game run.

## What I checked and how

**1. Cycle table, every form, before and after.**

`build/work/review-0011/diff_table.py` imports `tools/m68k/cycles.py` and the HEAD version
(`git show HEAD:tools/m68k/cycles.py`). It evaluates `base_cost` for all 65536 first words and groups the
changes by (op, size, source mode, destination mode). Output: `diff_table.txt`, 1906 opcodes in 58 groups.

| form | old | new | rule |
|---|---|---|---|
| ADD/SUB/AND/OR .B/.W #imm,Dn | 10 | 8 | 2.8 |
| ADD.L/SUB.L Dn,Dn and An,Dn; AND.L/OR.L Dn,Dn | 6 | 8 | 2.8 |
| ADDA.W/SUBA.W #imm,An | 14 | 12 | 2.8 |
| ADDA.L/SUBA.L Dn,An and An,An | 6 | 8 | 2.8 |
| ADDQ.W #n,An | 4 | 8 | 2.8 |
| ANDI.L #imm,Dn | 14 | 16 | 2.8 (reference 16, User's Manual 14) |
| BCHG/BSET #n,Dn | 12 | 10 | 2.8 / 2.9 (+2 at run time when n mod 32 >= 16) |
| BCLR #n,Dn | 14 | 12 | 2.8 / 2.9 |
| BCHG/BSET Dm,Dn | 8 | 6 | 2.9 (+2 at run time) |
| BCLR Dm,Dn | 10 | 8 | 2.9 |
| BTST Dn,#imm (invalid encoding) | 8 | 10 | 2.8 |
| TAS (An),(An)+ / -(An) / d16(An),abs.W / d8(An,Xn) / abs.L | 18/20/22/24/26 | 14/16/18/20/22 | 2.8 |
| DIVU, all 11 source modes | 140+EA | EA | 2.1 + 2.8 "complete check" (run time adds the divide time) |
| DIVS, all 11 source modes | 158+EA | EA | 2.2, same |

- Unexplained changes: **none**.
- Rule forms that did not change: **none**. MULS/MULU stay at 38 + EA by design (2.8: the rig keeps 38 in the
  table; the run-time part is 2n).
- No memory-operand or `.L #imm` form moved (for example `add.l (a0),d0` 14, `add.l #imm,d0` 16,
  `adda.l (a0),a0` 14, `adda.l #imm,a0` 16 are all unchanged).
- `cycles.py --check build/oracle/musashi_cycles.bin`: `entries=65536 mismatches=0`.
- The oracle's `check-timing-vectors` (`oracle-check-timing-vectors.log`): `table_differences=0`, which
  compares the reference's own per-opcode table.
- `tests/platform/test_cycle_rules.py`: `PASS: test-cycle-rules`.

Emitters:
- Bit forms: the static +2 is decided at translation time from `n & 0x10`. The dynamic +2 is
  `(mask >> 16) != 0`, with mask = `1 << (Dm & 31)`. Both apply to Dn destinations only (`bit.py:41-48`).
- MULS uses the helper (`muldiv.py:27`).
- `extra_max_cycles`: MULU/MULS 32, DIVU 136, DIVS 156, bit 2. These equal the maxima of the helpers, checked
  exhaustively or by sweep below.

**2. Data-dependent helpers.**

My model `build/work/review-0011/model.py` is written from the specification text (2.1, 2.2, 2.7) only.
- It reproduces all 27 DIVU, 32 DIVS and 14 MULS vectors of spec 2.4, 2.5 and 2.7 (`selftest_vectors.py`).
- Against the C helpers (`helpers_dump.c` includes `src/platform/m68k.h`, xorshift seed `0x0011C0DE`):
  - MULS: all 65536 sources;
  - DIVU and DIVS: 231 boundary pairs (dividends 0, 1, 0x7FFF, 0x8000, 0xFFFF, 0x10000, 0x7FFFFFFF,
    0x80000000, 0x80000001, 0xFFFF8000, 0xFFFFFFFF …; divisors 0, 1, 2, 0x7FFF, 0x8000, 0x8001, 0xFFFF …)
    plus 400000 random pairs, half of them built as `q * d + r` to hit the non-overflow path.
  - Result: **0 mismatches** in 65536 + 400231 cases.

Paths:
- Overflow: DIVU returns 10 and does not test the skip (`muldiv.py:125`, inside the non-overflow branch).
  DIVS returns 16/18 and tests on every non-zero divisor (`muldiv.py:114`, after the three branches).
- `0x80000000 / 0xFFFF`: 154, and the result special case is unchanged.
- Signedness: the magnitudes wrap as specified (`m68k.h:111-130`). `INT_MIN / |d|` never divides by -1, so
  there is no overflow in C.
- Divide by zero traps (rule 13). The helpers' 38 is never charged, and the spec's 38 + EA is moot for a run
  that stops.

The specification against the reference (rules only):
- DIVU: the same 15-step loop from 76, 4 added and 2 removed per short step. The overflow test is on the true
  quotient (>= 0x10000), which is equivalent to `D >> 16 >= d` for unsigned operands. Overflow costs 10 with
  no skip test.
- DIVS: base 12, +2 for a negative dividend, overflow +4, otherwise +110, the ±2 for a non-negative divisor,
  and +2 for each zero bit 1..15 of the magnitude quotient. The skip test comes after the data part on every
  non-zero divisor, including the 0x80000000/-1 case. `abs` of INT_MIN wraps, as the spec says.
- MULS: `((s << 1) ^ s) & 0xFFFF` on the 16-bit source, 2 per set bit.
- The specification is **right** for all three.

**3. Refresh skip and interrupt entry.**

- **Deadline arithmetic.**
  - `m68k_refresh` (`m68k.h:61`) charges when `cycles >= deadline` and sets `deadline = pre-charge + 896`
    (3.4; test `refresh-charge`: NOP at 895 no charge, at 896 charge, next deadline 1792).
  - `m68k_refresh_skip` (`m68k.h:71`) uses `>=`: ending exactly on the deadline skips (test `refresh-skip`
    840/841).
- **Two deadlines in one instruction.** The reference tests once. The DIVS maximum X = 1092 > 896 can leave the
  moved deadline at or before the next start, which is then charged. The game does the same; this is the
  reference's model, not a defect.
- **First refresh after reset.** `hw_reset` deadline = `(cycles / 896 + 1) * 896`, the reference's formula
  (unchanged).
- **Double or missing charges.**
  - `hw_sync` no longer charges (`sched.c:174`). `m68k_sync` charges once after the interrupt test
    (`m68k_rt.c:200-203`).
  - A boundary interrupt charges once at the handler's first instruction (`m68k_rt.c:235-237`). The
    `cycle_end = cycles + 1` bump stops that instruction from syncing again.
  - An in-instruction interrupt charges at the handler's first `INSN`. It syncs because `cycle_end` never
    exceeds `max(deadline, cycles + 1)`: `next_event_time` includes the deadline, the deadline only moves
    forward, and the bumps (`hw_update_irq`, the boundary entry) set `cycles + 1`.
  - I found no path that charges twice or never, except the deferred addresses (section C).
- **Phase.**
  - `(50 + (10 - phase) % 10) * 7` for phase 0..9 gives 350, 413, 406, …, 357. The range is 350-413.
  - `cycles` is never negative in the game: the frame-relative counter only drops at frame end, by the frame
    length, from at least that length.
  - Boundary acceptance samples the end of the previous instruction, before the refresh (1.3, 1.5). SR-write
    acceptance samples S + R inside the body (O4).
  - Level 4 = level 6 (one helper). A level-4 request made by acknowledging level 6 waits under mask 6.
- **STOP** traps in the game. **RTE** goes through the same in-instruction path.
- **Nesting:** a level-6 handler that lowers the mask takes level 4 inside that write, with that write's
  S + R.
- **Time never moves backwards.** `cycles` only grows except the frame rebase. The deadline only moves
  forward except the same rebase.
- **Deadline left in the past.** That happens only where the reference leaves it too (a skip that does not
  pass the next start), or at deferred addresses (section C).

**4. Sync-point contract.**

- Data-dependent costs go into `pending`, so every bus access inside the instruction still sees S, as spec 0
  requires.
- The skip runs after the body and uses the moved counter (3.8 correction). For shifts it runs before the
  register read, which has no bus access.
- At a deferred address `INSN` still adds `pending`, so the skip sees the true S. Only the sync and the refresh
  are skipped, the same as the rig.
- The `orig_` bodies used by the verifier have the skip and compare the deadline.
- None of the ten shipped hand functions contains MOVEM.L, a register-count shift, DIVU or DIVS. I decoded
  every instruction of the ten from `functions.json` (`ten_ops.py`). Their only changed-rule candidates are
  `bset/bclr #n,d16(An)` in `fn_041F34` and `fn_0C9D4E`, memory forms that did not change, and
  `lsl.l #3,d0` in `fn_008F32`, an immediate count. So only `fn_004D10`'s charge had to change, as the author
  says.
- Layout: see MF2. There is no save-state or snapshot that serialises `struct cpu`: no `sizeof` or `offsetof`
  of it outside tests and the harness.

**5. Out-of-brief changes.** See B1 and B2.

**6. Re-runs.** Mine, 11:21-11:35, on the author's clean 10:22 build (ten shipped), one at a time, after the
author's suite had ended:

| command | last line |
|---|---|
| `./dev check-timing-lead` | `PASS: check-timing-lead movie=level1 first_difference frame=159 line=22 pc=004E52 lead=154 polls=710 lead_min=0 lead_median=0 lead_max=0 lead_mean=0.0 nonzero=0` |
| `./dev check-platform-core` | `PASS: check-platform-core` |
| `./dev check-platform-sched` | `PASS: check-platform-sched` |
| `./dev check-cycles` | `PASS: check-cycles` |
| `./dev -- python3 tests/platform/test_cycle_rules.py` | `PASS: test-cycle-rules` |
| `./dev check-ref-pictures MOVIE=level1` | `PASS: check-ref-pictures held=level1:3600/3600 sound=level1:3600/3600` |
| `./dev check-ref-pictures MOVIE=idle` | `idle sound: … equal=3000` / `FAIL: check-ref-pictures held idle equal 2597 < 2624; held idle within 2692 < 2694` (expected; section A) |

The 35-poll state (fifteen shipped) no longer exists in the tree, so I could not re-run it. Its expectation
(`expected_level1.after.txt`) and my attribution above agree.

Quoted from the author's reduced suite (`build/work/timing-fix/final-test-ten.log`, same build), not re-run
by me:
- `PASS: check-translate functions=5202 instructions=107284 untranslated=0`
- `PASS: check-verify-leaf accepted=14 mutants_rejected=74/74 open_attacks=1`
- `PASS: check-hand functions=10 executed=8 never_executed=2 readability_debt=3`
- `PASS: check-movies movies=8 configs=2`
- `PASS: check-difftest`

Its `check-ref-pictures` sound column is every frame on all eight movies, attract now 9000/9000. Held is at
or above the floors except idle.

**7. Other.**

- Files outside the brief:
  - the four in `timing-fix-outside-brief.patch`, declared;
  - `mk/game.mk` (orchestrator decision, `-include` at the end, correct);
  - `dev` (`HEAVY_TARGETS`, not in any patch);
  - `candidates/fn_004D10` (a charge copy).
- Comments: the new ones explain why: the reference model (`m68k.h:68-70`), the INT_MIN wrap
  (`m68k.h:116-117`), the refresh kept in `cycle_end` (`sched.c:164-166`), and why the harness reuses bits of
  `cycles` (`harness.c:735-738`). The `# add.b #imm,d0` labels in `test_cycle_rules.py` name opaque encodings.
- One check became easier: `test_vint`'s bound went from 1152 to 1271 (`test_sched.c:371`). That is exactly
  788 + 56 + 413 (the largest entry) + 14 (the refresh that 1.5 now places after it), so it follows a rule.
- Performance: see S3.
