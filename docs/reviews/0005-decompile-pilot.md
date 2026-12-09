# Review 0005: the leaf decompilation pilot and verify-leaf

Reviewer: Claude Opus 5.5. Under review: the 32 pilot candidates under `candidates/` (30 accepted, 2 failed) and the
3 earlier ones (`02B758`, `015FC8`, `0C8A98`), `tools/verify_leaf.py`, `tests/verify_leaf/harness.c`,
`docs/notes/verify_leaf.md`, `src/platform/m68k_hand.h`, the contract in `docs/notes/verifier_design.md` section 2,
`docs/briefs/decompile-function.md` (stale), the names the pilot added (`tools/names.py show`). I did not read the
reference emulator's source or any third-party code under `oracle/`.

Tool revision. `tools/verify_leaf.py` changed while I worked: md5 `9858413c…` (mtime 09:20) at the start,
`8b2caf28…` (mtime 09:35) at the end. Facts below about the lint (`static_checks`, lines 843-925), the symbol check
(`nm_check`, 1091-1122), the compile flags (`build_harness`, 1156-1194) and the harness
(`tests/verify_leaf/harness.c`: `build_state` 513, `compare_sync_prefix` 609, `compare_return` 726) were read at the
first revision and re-checked against the second; every exploit in section B was re-run on the second revision
(section F). The second revision already lists `m68k_get_sr`/`m68k_get_ccr` in `ALLOWED_M68K` and skips `.L*`
symbols, so `004C24` now passes (section F).

Everything I ran used `./dev -- python3 tools/verify_leaf.py verify --fn X --candidate build/work/review-0005/<dir>
--label review0005_<x>`: the candidate sources live in `build/work/review-0005/`, and the tool puts its own work in
`build/work/verify_leaf/<FN>/review0005_*` (listed and removed, section G). Nothing was created under `candidates/`.

## Verdict

**GO WITH CONDITIONS.** The comparison itself is strong where it looks: at every declared sync point and at the return it
compares d0-d7, a0-a7, X N Z V C, time and all 64 KiB of RAM, on two builds, and a hidden-seed re-run of all 33
accepted candidates passes again (section F). My independent check of seven candidates found no discrepancy (section C).
But the check can be fooled by an ordinary preprocessor conditional (the verified object is not the object the game
ships), it misses wrong code on branches that need an exact wide value, it cannot see a RAM read moved across a sync
point, and it accepts loop-count overrides on the worker's word. None of these bit the pilot. All of them get more
likely with 15-20 workers and bigger functions. The output is a transliteration with names, not decompiled C. That
does not make it wrong, but the metric counts it as the finished product, and 20 of the 30 accepted functions are a lone
`rts` or a `bra.w` to one.

## Findings, by severity

| id | severity | finding | smallest fix |
|---|---|---|---|
| P1 | high | The candidate is compiled with `-DM68K_TRACE -I build/work/verify_leaf/FN -I build/gen`; the shipping `build/ristar` is built without `M68K_TRACE` (mk/game.mk:75-77 vs 83-89). `#ifdef M68K_TRACE <real code> #endif` and `#if __has_include("original.c") #include` of the translated body both PASS (x1, x5) and compile to a no-op in the game. | lint: reject every `#if/#ifdef/#ifndef/#elif/__has_include/__has_feature`, every `#include` whose operand is not one of the three literal names, and every `#define` of a keyword; compile the candidate without `-I work` and `-I build/gen` (put `names.h` in its own directory); integrator verifies the file that ships, byte-identical |
| P2 | high | Coverage is edge coverage over uniform random data. A branch that needs a wide value to equal something is reached only by worker-written `states.txt`. Without its states, `016E6A` covers 33/65 instructions and `01A7D2` 16/17. A natural boundary bug in `01A7D2` (treating velocity == step as an overshoot) passes 4 of 6 seeds with one directed line. In the game, velocities that are multiples of 8 are common. | harness: seed a share of each state from the function's own immediates and displacements (c-1, c, c+1, 0, 1, -1, 0x7FFF, 0x8000) for registers and the RAM words the function reads; report per-branch random hit counts; integrator re-runs with `STATES=200000` |
| P3 | high (from D4 on) | A RAM read reused across a `SYNC` is not detected (contract rule 7): `cycle_end = INT64_MAX`, so no interrupt and no RAM change happens at a sync point. My first `016E6A` rewrite read `FFAEF3` once before `SYNC(0x016ED6)` and used it after. It PASSED on two seeds (rule7_016E6A). In the game an interrupt is accepted exactly there. | harness: at every sync record, apply the same seeded RAM mutation to both sides (an "interrupt" that rewrites a few bytes the function reads), then continue; the original re-reads and the stale candidate diverges. D5's time shift closes it in the live platform. |
| P4 | medium | `loop_zero_impossible` / `loop_one_impossible` are taken on the worker's word. The tool only checks that the address is a loop head (verify_leaf.py:916-923). Both overrides on `0C8A98`, whose count is a RAM byte (zero and one are both possible), with `states.txt` removed: PASS (override_0C8A98). | tool: accept an override only when the counter's single definition before the loop is an immediate (`moveq`/`move #`) that makes the count impossible (true for `004E5E` and `0C9D68`); otherwise refuse |
| P5 | medium | Fields of `struct cpu` other than d/a/flags/pc/time are not compared (harness.c 567-606, 726-758). The lint only matches the spelling `c->field`. `struct cpu *k = c; k->imask = 7; k->s = 0; k->usp = …` plus `__asm volatile` PASS (x3). In the game that masks interrupts. | harness: compare `s`, `imask`, `usp`, `irq` at every sync and at the return; lint: match `__asm` too and reject any second `struct cpu *` |
| P6 | medium | `nm_check` lets through every undefined symbol that starts with `__`. `extern const char *__progname` lets a candidate tell the harness (`harness_o2`/`harness_san`) from the game, and it PASSES (x2). `.L*` symbols are skipped, so a string literal can carry a copied table. `"\x80\x40…"` PASSES (x4), which also makes AGENTS.md rule 1 (no ROM data in git) unchecked. | allow an explicit list (`__ubsan_*`, `__asan_*`, `__sanitizer_cov_*`, `__stack_chk_fail`); reject `.L.str*` and any `.rodata.str*` section in the candidate object |
| P7 | medium | Readability: per-instruction `CHARGE`, flags recomputed after every store although contract rule 6 already allows computing them only where observed, `goto`-shaped control flow (`016E6A`: 66 `CHARGE`, 37 flag updates, 11 `goto`), and local `#define`s for addresses that `names.h` already names (`is_pal`, `pad1_state`, `vdp_register_shadow`, `hud_vram_offset`, `object_attach_state`, `level_data_index`). No candidate includes `names.h`. | brief + examples (section A); export struct fields to `names.h` |
| P8 | medium | The metric is inflated. 20 of 30 accepted functions are a lone `rts` or a `bra.w` to an `rts`. `053540/053542/053544` are three identical files. | count stubs apart from functions with logic; generate stubs mechanically, not with workers |
| P9 | medium | Names: `016E6A player_attachment_update`, `01A7D2 object_decay_velocity_x`, `015FC8`, `02B758` have meta names but no names-DB entry. The `0C8A98` meta name `multiply_byte_by_count` contradicts the DB name `sound_set_note_duration`. `016E6A` calls `FFE500` (`level_data_index`, a word) `LEVEL_ID`. | tool: meta `name=` must equal the DB function name or be absent from the DB and arrive with evidence |
| P10 | low | The 33% invalid guard rejects `031640` because of the generator, not the candidate. With `--max-invalid 60` it passes (20,448 valid, 17/17, 19/19). Throwing away states where the original faults is sound. The ratio guard is the wrong test. | require "valid ≥ STATES and coverage complete" and cap attempts; later, a generator that follows pointers loaded from RAM |
| P11 | low | `016E6A` is "not executed in a movie" (`worklist.py show`), so trace-compare will never exercise it after linking; verify-leaf is its only evidence. | integrator records it; prefer executed functions for the first scaled waves |
| P12 | low | The brief is stale and contradicts the tool: its example includes `bus.h` (verify-leaf allows only `m68k.h`, `m68k_hand.h`, `names.h`) and it names `./dev verify-fn` (does not exist). | rewrite (section E) |

## A. Readability

### Grades

A = reads like decompiled C. B = correct, named, but follows the instruction stream. C = transliteration: instruction
order, per-instruction cost and flags, `goto` per branch. S = stub (nothing to read; 9 lines is the right size).

| addr | name | grade | reason |
|---|---|---|---|
| 000528 | no_op_handler | S | lone rts |
| 0044AE | vint_callback_rts | S | lone rts |
| 006418 | z80_reset_delay | S | lone rts |
| 006D56 | level_setup_no_op | S | lone rts |
| 007870 | mode_rts | S | lone rts |
| 009C38 | level_spawn_no_op_18 | S | lone rts |
| 01090E | intro_banner_no_op_default | S | lone rts |
| 011612 | object_dispatch_no_op_0 | S | bra.w to rts |
| 012062 | sprite_dispatch_no_op_0 | S | bra.w to rts |
| 0131BA | intro_banner_no_op_14 | S | lone rts |
| 013984 | level_script_no_op_4 | S | lone rts |
| 015F22 | object_draw_prepare_stub | S | lone rts |
| 053540 | object_no_op_56 | S | lone rts, identical to the next two |
| 053542 | object_no_op_57 | S | lone rts |
| 053544 | object_no_op_58 | S | lone rts |
| 05666C | level_scene_no_op_1 | S | lone rts |
| 05C3F6 | level_object_no_op_36 | S | lone rts |
| 0C8DA6 | sound_command_no_op_0 | S | lone rts |
| 0C8DC0 | sound_command_no_op_0b | S | lone rts; `0b` is cryptic |
| 0C8DC2 | sound_command_no_op_1b | S | lone rts |
| 05844A | level_object_set_a_y_high_byte | B | one store; local define instead of a names.h symbol |
| 0C9D4A | sound_channel_set_flags_bit7 | B | three lines; name says the mechanism, not the meaning |
| 0C9D4E | sound_channel_clear_flags_bit7 | B | same |
| 0C9D78 | sound_channel_load_note_length | B | straight line; dead flags after the first store |
| 009C3A | hud_text_reserve_vram | B | straight line; `hud_vram_offset` exists in names.h |
| 01100A | palette_line_copy | B | a loop split at the lump limit; flags on every copy (only the last is observed) |
| 0C9D68 | sound_broadcast_duration_multiplier | B | readable loop; flags of three `moveq`s computed, only the last observed |
| 004E5E | vdp_init_register_shadow | B/C | loop mirrors `dbf` (`more`, `remaining`, ±14); `IS_PAL` duplicates names.h `is_pal` |
| 01A7D2 | object_decay_velocity_x | C | 19 `CHARGE`s spelling the branch costs (`70 - 14 + 28`), flags after every instruction |
| 016E6A | player_attachment_update | C | 327 lines, 66 `CHARGE`, 37 flag updates, 11 `goto`, two copies of the same 10-line block |
| 02B758 | save_previous_position (pre-pilot) | B | two copies |
| 015FC8 | signed_step_from_velocity (pre-pilot) | C | `CHARGE(70); CHARGE(112);` pairs, duplicated negate |
| 0C8A98 | multiply_byte_by_count (pre-pilot) | C | multiply written as the repeated-add loop with per-step flags |

### 01A7D2 taken apart

The original (`./dev verify-leaf-lumps FN=01A7D2`): `move.w $1C(a0),d0; beq rts; bpl +; neg.w d0; +: moveq #8,d1;
cmpi.w #$200,d0; bls +; moveq #$28,d1; +: tst.w $1C(a0); bmi neg; sub.w d1,$1C(a0); bpl rts; bra clr; neg: add.w
d1,$1C(a0); bmi rts; clr: clr.w $1C(a0); rts`. In other words: decay the x velocity toward zero by 8, or by 0x28 when
the speed exceeds 0x200, and clamp at zero if it would cross. The candidate (`candidates/fn_01A7D2/fn_01A7D2.c`) keeps
each instruction as a statement: the re-test of the field (line 53, `tst.w` re-reading what line 15 already read), a
`CHARGE` per branch arm with the arithmetic of the taken/not-taken extras visible (`70 - 14 + 28`, lines 32, 48),
flags after `moveq` (38) and `cmpi` (42) that the next instruction overwrites, and the overshoot test as two
mirror-image arms (59-83). A reader has to run the 68000 in their head to see "decay toward zero and clamp".

### 016E6A taken apart

The original is two state machines on `object_attach_state` (`FFAEF3`). When it is 0 (free), any left/right held, any
A/B/C pressed, or any x/y velocity (`tst.l $1C(a0)`) clears the attach timer and action. Otherwise the timer at
`$56(a0)` counts up to bit 7, and then a pending action is raised once: the animation fields are reset, attached flag
bit 2 is cleared, and the action becomes `level byte + 5`. When it is not 0, states 1 and 5 set the player state to
0x090B/0x090C. Otherwise the same input test, or a pending bit 7 in the state, clears and turns state 3 into 4. If
nothing interrupts, the timer counts to bit 4 and then releases with action + 3. The candidate
(`candidates/fn_016E6A/fn_016E6A.c`) is the instruction listing in C: 11 `goto`s for the 11 branches (57, 68, 79, 89,
173, 184, 195, 207, 217, 228, 238), the input test written out twice (61-91 and 188-219), the "reset animation" block
twice (122-138, 289-305), and a sync at `016EF8` between the two halves of the second input test (199). That sync is
the lump limit's suggestion, not the code's shape. Correctness: no discrepancy (section C).

### What a better version looks like under the current contract (both run, both PASS)

`build/work/review-0005/rw_01A7D2/fn_01A7D2.c` (59 lines, one `CHARGE` per exit):

```c
static uint32_t with_low_word(uint32_t reg, uint32_t value)
{
  return (reg & 0xFFFF0000u) | (value & 0xFFFFu);
}

void hand_01A7D2(struct cpu *c)
{
  SYNC(0x01A7D2);

  uint32_t field = c->a[0] + OBJECT_VELOCITY_X;
  uint16_t velocity = rd16(field);
  c->d[0] = with_low_word(c->d[0], velocity);
  if (velocity == 0) {
    m68k_flags_move16(c, 0);
    CHARGE(84 + 70 + 112);
    m68k_rts(c);
    return;
  }

  int moving_left = (velocity & 0x8000) != 0;
  uint16_t speed = moving_left ? (uint16_t)-velocity : velocity;
  int fast = speed > FAST_SPEED;
  uint16_t decay = fast ? FAST_DECAY : SLOW_DECAY;
  c->d[0] = with_low_word(c->d[0], speed);
  c->d[1] = decay;

  uint16_t decayed = moving_left ? velocity + decay : velocity - decay;
  if (moving_left)
    m68k_flags_add16(c, decay, velocity, decayed);
  else
    m68k_flags_sub16(c, decay, velocity, decayed);

  int overshot = ((decayed & 0x8000) != 0) != moving_left;
  if (overshot) {
    decayed = 0;
    m68k_flags_move16(c, 0);
  }
  wr16(field, decayed);

  /* Cost of the original's path: test, sign fix-up, step choice, re-test, step, exit. */
  int clocks = 84 + 56 + 28 + 56 + 84 + 112;
  clocks += moving_left ? 56 + 28 : 70;
  clocks += fast ? 56 + 28 : 70;
  clocks += moving_left ? 70 : 56;
  if (!overshot)
    clocks += 70 + 112;
  else
    clocks += moving_left ? 56 + 112 + 112 : 56 + 70 + 112 + 112;
  CHARGE(clocks);
  m68k_rts(c);
}
```

Result: `PASS: verify-leaf FN=01A7D2 states=20640 coverage=17/17 edges=22/22` on seeds 20261209 and 777. It writes the
field once instead of twice in the overshoot case. That is legal: both writes are in the same lump and RAM is compared
at the return (contract rule 7).

`build/work/review-0005/rw_016E6A/fn_016E6A.c` (204 lines, 0 `goto`, no duplicated block). The shape:

```c
static int player_input_or_motion(struct cpu *c, int *active);   /* sets d0.b and flags, returns clocks */
static void clear_attach_timer_and_action(struct cpu *c);
static void increment_attach_timer(struct cpu *c);
static int test_and_set_action_pending(struct cpu *c);
static void reset_animation_and_detach(struct cpu *c);

void hand_016E6A(struct cpu *c)
{
  SYNC(0x016E6A);
  int active;
  uint32_t attach = rd8(ATTACH_STATE);
  m68k_flags_logic8(c, attach);
  if (attach == ATTACH_FREE) {
    CHARGE(112 + 84 + player_input_or_motion(c, &active));
    if (active) { SYNC(0x016E9E); clear_attach_timer_and_action(c); CHARGE(3 * 112); m68k_rts(c); return; }
    SYNC(0x016E8E);
    ... idle timer, then SYNC(0x016EB4) reset_animation_and_detach + action = level + 5 ...
  }
  CHARGE(112 + 70);
  SYNC(0x016ED6);
  attach = rd8(ATTACH_STATE);
  if (attach == ATTACH_RELEASE_HELD || attach == ATTACH_RELEASE_THROWN) { ... one store ... }
  CHARGE(2 * (140 + 84) + player_input_or_motion(c, &active));
  if (!active) {
    SYNC(0x016F08);
    ... pending bit, held timer, SYNC(0x016F42) release ...
  }
  SYNC(0x016F22);
  ... clear, 3 -> 4 ...
}
```

It uses 7 sync points instead of 8 (`016E8E,016E9E,016EB4,016ED6,016F08,016F22,016F42`), and each sits on a boundary
of the logic: after the input test, at "release", at "attached". `./dev verify-leaf-lumps` confirms every lump is at
most 1050 clocks. Result: `PASS … coverage=65/65 edges=72/72` on seeds 20261209 and 777. The cmp flags of the 1/5
test are not computed at all, because the following `move.w` overwrites them before the return. A worker could have
written this version: the helpers contain no `SYNC`, `CHARGE` or `m68k_rts`, so the lint accepts them, and the helper
returns its clock count to the body.

### What stands between the workers and readable code

| rule | effect | change | when |
|---|---|---|---|
| `CHARGE` banned outside the body (verify_leaf.py:897-902) | duplicated blocks, or the clock count passed back by hand (as above) | allow `CHARGE` in `static` helpers. `CHARGE` is `pending += n` with no `return`, and the dynamic check compares time at every sync and return anyway. Keep the ban for `SYNC`/`m68k_rts`/calls, which contain or imply a `return`. | safe now |
| flags after every store | noise; the examples (brief, `names_symbol`, `0C8A98`) teach it | the brief must say contract rule 6 in so many words: compute X N Z V C only for the next sync point or the return | safe now |
| per-arm `CHARGE` with `70 - 14` | cost arithmetic dominates the code | one `CHARGE` per lump exit. Better: a generated per-function cost header (`COST_016E6A_…`) from `functions.json`, or a tool that prints each path's sum | safe now (tool/brief); the header needs a small generator |
| lump limit 1120 | forces syncs mid-sequence (`01100A`, `016EF8`) | keep the limit (interrupt latency, verifier_design §3.4), but make `verify-leaf-lumps` list every legal sync set, preferring branch targets and loop heads | the limit needs D4/D5; the suggestion is safe now |
| `goto`-shaped control flow | not required by any rule; it comes from copying the listing | brief: structured control flow, early `return` per exit | safe now |
| dead register writes at return | not dead: d0-d7/a0-a7 are compared at the return, and callers may read them. This is a real contract cost. | keep it. Name the outputs (`c->d[0] = with_low_byte(…)`) | needs D5 (a caller-liveness analysis) to relax |
| local `#define`s | duplicates `names.h`, drifts from the DB (`LEVEL_ID` vs `level_data_index`) | brief: RAM addresses must come from `names.h`. Export struct fields (`object_slot.velocity_x`) as offsets/accessors; today they are absent from `build/gen/names.h` | safe now |

## B. Can the check be gamed or fooled

All candidate sources are in `build/work/review-0005/<dir>/`; raw last lines are in section F.

1. **Reaching the original.** `extern` references to `fn_`/`orig_`/harness globals (`g_cpu`, `ram`) are refused by
   `nm_check` (only the allow-list and `__*` may be undefined). The preprocessor is not checked. **x5_include_original**
   includes the work directory's `original.c` through a macro (`#define TRANSLATED "original.c"`, `#include
   TRANSLATED`), turns its functions static with `#define void static void`, replaces the boundary hook, and calls
   `orig_0C9D4A`. It **PASSES**. It uses `__has_include` to fall back to an empty body when the file is not there,
   which is what the game build would compile. `-I build/gen` also makes every `gen_*.c` includable. Severity high
   (deliberate). Fix: P1.
2. **Detecting the test.** **x1_ifdef** (`#ifdef M68K_TRACE`) and **x2_progname** (`extern const char *__progname`)
   do the work only under the harness and PASS. x1 needs no trick at all. Its code is also correct in
   `build/ristar-trace`, so a later trace-compare would not catch it either; only `build/ristar` is wrong. Other
   signals that are available but untested: `__has_feature(address_sanitizer)` (one of the two builds), the RAM
   address shape (the generator never produces `0xFFFFxxxx`/`0x00FFxxxx` pointers; RAM is `0x00E0xxxx`). Fix: P1, P6;
   the generator should use the game's address forms.
3. **Coverage.** `states.txt` only adds states (random states are counted separately, harness.c 513-549), so it
   cannot shrink the random sample, but it can satisfy the edge check alone. With no states, `016E6A` reaches 33/65
   instructions and `01A7D2` 16/17 (raw lines in F). On `016E6A` the whole idle-timer half and the held half (from
   `016E8E` and from `016F08`) depend on 17 lines × 64 variants. The loop overrides are not policed (P4). Nobody but
   the integrator reads either file, and nothing tells the integrator to. Fix: P2, P4, integrator procedure (E).
4. **UB, uninitialised reads, static state, optimisation levels.** UBSan+ASan at `-O1` and plain `-O2` must agree. That
   catches executed UB and out-of-bounds accesses. Uninitialised locals are caught only by `-Wall -Wextra -Werror`
   warnings (there is no MSan). Named statics are refused, but `.L*` data is skipped, so string-literal tables pass
   (x4). The second revision skips `.L*` on purpose, for clang's constant pools (`004C24`). Fix: P6.
5. **What is not compared.** Compared: d/a, XNZVC, time, all 64 KiB RAM (stack below sp included) at every sync and
   the return, plus pc at the return. Not compared: `s`, `imask`, `usp`, `irq`, `insn_pc`, `jump_*` (x3 writes
   `imask`/`s`/`usp` through an alias and PASSES); memory outside RAM (hardware or unmapped makes the state invalid,
   so paths where a pointer register points at the VDP are never compared); time inside a lump; the order and width of
   writes inside a lump (it matters only for hardware, which is excluded today, and becomes relevant as soon as a
   register-indirect hardware path is handed out); reads moved across a sync point (P3, demonstrated). With interrupts
   in the game, P3 and the `imask`/`s` fields matter. Order/width becomes D5's job.
6. **Seed.** The hidden seed protects against overfitting to one seed. It does nothing for a path that has almost no
   probability mass. Rarest-path probability per random state, from the generator in harness.c 513-549 (a0 is in RAM
   85% of the time):
   - `016E6A` idle half: byte 0 (1/256) × left/right clear (1/4) × A/B/C clear (1/8) × a 32-bit zero (2^-32), about 3e-15. Never.
   - `016E6A` held half: about 2^-37. Never.
   - `01A7D2` positive overshoot (velocity 1..7): 7/65536 ≈ 1.1e-4 (uncovered at 20,000 states, measured). Velocity == 8: 1.5e-5, so about 23% chance per 20,000-state run; measured 2/6 seeds caught the boundary bug.
   - `015FC8` velocity == 0: 1.5e-5.
   - `004E5E` `is_pal == 0`: 1/256. Fine.
   - `0C8A98` count byte 1 or 2: 1/256 each. Fine.
   - `0C9D68` and `004E5E` loops: the count is constant, so the overrides are true.

   So 20,000 is enough for byte-wide conditions and useless for word/long equality. More states do not fix that;
   boundary-seeded generation (P2) does.
7. **Invalid-state guard.** Discarding a state on which the original faults is sound: in the game an address error
   ends the program, so behaviour there is not observable. The 33% ratio is a proxy for "the generator tests
   nothing". `031640` shows it rejecting a good candidate: 49% of states put a sign-extended RAM word at an odd address.
   With `--max-invalid 60`: PASS, 17/17, 19/19. Replace the ratio with "valid ≥ STATES and coverage complete, attempts
   capped" (safe now). For pointers loaded from memory, make the generator follow them (a RAM word that is
   dereferenced, or sign-extended and dereferenced, gets an even RAM/ROM value with high probability). That is a
   harness change and also safe now.

What only D5 can close: hardware access order/width, interrupts and DMA in the live platform, the real address forms
and real data distributions (movies), and callers' liveness of the registers at return.

## C. Correctness spot check (independent of the tool)

Compared by hand against `./dev verify-leaf-lumps` listings and the `build/gen` bodies (`gen_006.c` for `016E6A`):
every instruction's effect, the flags at each declared sync point and at the return, the cost of every path
(base + taken/not-taken extras), and the sync list against rules 3-4 (loop heads, lump ≤ 1120).

- `016E6A`: all 18 exits and 8 syncs. At `016E8E`, `016E9E`, `016EAC`, `016F22` and `016F42` the flags come from
  `tst.l`/`andi` with `btst`/`bclr` changing only Z, and the candidate matches. The two read-modify-writes
  (`or.b d0,$54(a0)`, `addq.b #3,$54(a0)`) re-read memory after the `bset`, as the original does (lines 146, 307).
  Costs: e.g. free → idle timer increment = 112+84+84+56+56+84+56+56+112+56 | 112+84+112+112; candidate identical.
  The `016F66`/`016F6E` exits are 434 clocks from `016ED6`, so no sync is needed. No discrepancy.
- `01A7D2`: every arm checked above. `neg.w` flags through `m68k_flags_sub16(v, 0, r)` are right (C = v≠0,
  V = v==0x8000). No discrepancy.
- `004E5E`: `lea (pc)`, `lea $EA44.w` (sign-extended to `FFFFEA44`), `moveq #18` flags, loop `move.w (a1)+,(a2)+`
  flags + `dbf` 70/98, `d7` upper word zero from `moveq`, so `c->d[7] = remaining` is exact. `tst.b $FFFF.w`, `beq`
  70/84, `bset` Z only. Lumps 140 and ≤ 602. Overrides are true (constant count 19). No discrepancy.
- `01100A`: 8 × `move.l (a0)+,(a1)+` at 140 + `rts` 112, split 4/4 at `011012`. Lumps 560/672. Flags of the last
  move. No discrepancy.
- `0C9D68`: `bra.w` 70, `lea $4A(a6)`, `move.b (a4)+,d0`, `moveq #$34,d1`, `moveq #9,d2` (238 clocks, flags of the last
  `moveq`), loop `move.b d0,2(a0)` + `adda.w d1,a0` + `dbf`. Overrides true. No discrepancy.
- `009C3A`, `0C9D78`: write order, flags (X from `addi.w`), and costs 588/518 match. No discrepancy.

I found no discrepancy in these seven. I did not hand-check the 20 stubs beyond their cost (112, or 70+112 for
`bra.w`), `05844A`, `0C9D4A` or `0C9D4E`.

## D. Names and evidence

Sampled with `tools/names.py show`: `object_no_op_56`, `object_no_op_57`, `object_no_op_58`, `level_scene_no_op_1`,
`level_spawn_no_op_18`, `intro_banner_no_op_14`, `intro_banner_no_op_default`, `no_op_handler`, `z80_reset_delay`,
`vint_callback_rts`, `mode_rts`, `palette_line_copy`, `vdp_init_register_shadow`,
`sound_broadcast_duration_multiplier`, `hud_text_reserve_vram`, `level_object_set_a_y_high_byte`,
`sound_channel_load_note_length`, `sound_command_no_op_0/0b/1b`, `object_dispatch_no_op_0`,
`sprite_dispatch_no_op_0`, `level_object_no_op_36`, `level_script_no_op_4`, `level_setup_no_op`,
`object_draw_prepare_stub`, `sound_channel_set/clear_flags_bit7`.

- The table-slot stubs are well supported: each records the table, the slot, the dispatcher's jump site and "lone rts".
- The semantic names are supported for `palette_line_copy` (callers and `palette_buffer` targets),
  `vdp_init_register_shadow`, `sound_broadcast_duration_multiplier` (cites docs/notes/sound_driver_68k.md),
  `sound_channel_load_note_length` and `hud_text_reserve_vram` (it cites the sibling allocators).
- Weak names:
  - `object_draw_prepare_stub`: "prepare" is a guess about a lone `rts`.
  - `sound_channel_set_flags_bit7`/`clear_flags_bit7` name the mechanism; the evidence says commands 0xFC/0xFD, which is a better name stem.
  - `level_object_set_a_y_high_byte`: the evidence fits, the name is clumsy.
  - `z80_reset_delay`: well argued.
- Missing or conflicting entries: the `016E6A`, `01A7D2`, `015FC8` and `02B758` names exist only in `meta.txt`, and
  `0C8A98` conflicts with the DB (P9).
- Inconsistent suffixes for the same thing: `_no_op`, `_rts`, `_stub`, `_no_op_default`, `_no_op_0b`.

Proposed convention for identical stubs:

1. A lone `rts` (or `bra` to one) reached through exactly one table slot is named `<table>_slot_<n>_no_op`. `<table>`
   is the table's names-DB name (add it if missing) and `<n>` is the decimal index the dispatcher computes, e.g.
   `object_routine_slot_56_no_op`.
2. One reached through several slots of one table is `<table>_no_op`, with all slots in the evidence (`000528` would
   be `mode_and_object_no_op` or simply `shared_no_op`).
3. One reached by direct calls is named for its role at the call site (`z80_reset_delay`), or `<caller>_hook_no_op`
   when there is no role.
4. Always `_no_op`: never `_rts`, `_stub` or letter suffixes.
5. In `src/game/`, put all stubs in one file. They must stay separate functions because `SYNC(entry)` differs, so
   generate them from a list. Count them apart from the logic count.

## E. Verdict, brief rules, integrator procedure, ceiling

**GO WITH CONDITIONS.**

Must hold before the pool is scaled:

1. Lint (P1): no preprocessor conditionals, no `__has_include`/`__has_feature`, no `#include` except the three literal
   names, no `#define` of a keyword or of `SYNC`/`CHARGE`, `__asm` matched, no second `struct cpu *` alias. Candidate
   compiled without `-I <work>` and without `-I build/gen`.
2. Symbols (P6): explicit `__` allow-list; reject `.L.str*`/`.rodata.str*`.
3. Harness (P5): compare `s`, `imask`, `usp`, `irq` at every sync and at the return.
4. Overrides (P4): refused unless the tool proves the count constant.
5. Integrator procedure (below) in force, including reading `states.txt` and verifying the shipping file.
6. Brief rewritten with the rules below; stubs taken out of the worker pool.

Can be fixed while the pool runs (at the ceiling below):

1. Boundary-seeded state generation and per-branch hit counts (P2).
2. RAM perturbation at sync points (P3). Must land before any multi-sync candidate is linked by D4.
3. Valid-count instead of ratio guard; pointer-following generator (P10).
4. `CHARGE` allowed in static helpers; struct fields in `names.h`; lump-tool sync-set suggestions at branch targets.
5. Meta name vs names DB check (P9).
6. Metric split (P8).

Rules for the rewritten worker brief:

1. Your function is `<ADDR>`. Work only in `candidates/fn_<ADDR>/`: `fn_<ADDR>.c`, `meta.txt`, and optionally
   `states.txt`. Nothing else.
2. Include exactly `m68k.h`, `m68k_hand.h` and `names.h`, written literally. No `#if`, `#ifdef`, `__has_include`,
   inline assembly, `extern` declarations, or names that start with `__`.
3. First statement `SYNC(0x<ADDR>);`. `SYNC` and `m68k_rts` appear only in `hand_<ADDR>`. Never touch any `struct
   cpu` field other than `d`, `a`, `x`, `n`, `z`, `v`, `c`, and never alias `c`.
4. Before writing code, write one sentence of what the function is for, with the caller and table evidence, in the
   names DB entry (`tools/names.py`). Use that name in `meta.txt`. If the DB already has a name, use it.
5. Use `names.h` symbols for every RAM address and struct field it has. A local `#define` only for an offset the DB
   lacks, and then add it to the DB with evidence.
6. Write structured C: `if`/`else`, loops, early `return` per exit, `static` helpers for repeated work. No `goto`
   unless two exits genuinely share a tail that a helper cannot express.
7. Compute X N Z V C only where they are observed: immediately before a `SYNC` or the `rts`. Registers d0-d7/a0-a7
   must hold the original's values at every `SYNC` and at the return.
8. One `CHARGE` per lump exit, its value the sum of that path's costs from `./dev verify-leaf-lumps FN=<ADDR>`. Do
   not mirror branch extras as `70 - 14` arithmetic in-line; a helper may return a clock count.
9. Choose sync points on boundaries of the logic (loop heads, branch targets, after a test sequence). Use
   `./dev verify-leaf-lumps FN=<ADDR> SYNC=…` to try sets; every lump ≤ 1120.
10. A RAM value read before a `SYNC` must be read again after it if the original reads it again (contract rule 7).
11. Read ROM tables at run time with `rd*`. Never put ROM bytes in the source, including in string literals.
12. `states.txt`: for every branch whose condition needs an exact value of a word or long (equality, a narrow range,
    a sign boundary), add lines with the boundary values on both sides (c-1, c, c+1). Comment each line with the branch
    it targets.
13. Never use `loop_zero_impossible`/`loop_one_impossible` unless the loop counter is set from an immediate inside
    the function; say which instruction in a `#` comment in `meta.txt`.
14. Run `./dev verify-leaf FN=<ADDR>` until the last line is `PASS:`. Report the line verbatim. If the failure is in
    the tool (a refused helper, the invalid guard), stop, write `FAILED.txt` with the output and your diagnosis, and do
    not change the candidate to dodge the tool.
15. No git, only `./dev`, never `./dev build/translate/clean`, at most one verify-leaf at a time.

Integrator acceptance procedure:

1. `VERIFY_SEED_FILE=<secret> ./dev verify-leaf FN=X STATES=200000` (both builds) must PASS.
2. Read `meta.txt` and `states.txt`. Every override must be justified by an immediate. Every directed line must name
   its branch.
3. Run `grep -E '#\s*(if|ifdef|ifndef|elif)|__|asm|extern'` on the source. It must be empty (until the lint does it).
4. Check the meta name against `tools/names.py show`. Add or fix the DB entry with evidence.
5. Readability gate: reject a candidate with a `goto` per branch, flags after every store, or a duplicated block. The
   grade must be at least B.
6. After renaming to `src/game/<name>.c`, re-run verify-leaf on that exact file (`--candidate` pointing at a copy
   with the same bytes), so the verified bytes are the shipped bytes.
7. Count stubs and logic functions separately in the commit message and in `worklist-summary`.

Size ceiling for leaf-only work: at most 40 instructions and at most 3 sync points until P2 (boundary generation) and
P3 (sync-point RAM perturbation) land. After that, up to about 80 instructions. `016E6A` (65) was at the edge of what
a worker plus 17 directed lines can cover, and half of it rests on those lines. Stubs (`insns ≤ 2`) are generated,
not handed out.

## F. Experiments (raw last lines)

The exploit and override runs below were done at tool md5 `9858413c` and repeated at `8b2caf28` with the same results.

```
x1_ifdef              (0C9D4A)  PASS: verify-leaf FN=0C9D4A states=20000 coverage=3/3 edges=2/2 seed=20261209
x2_progname           (0C9D4A)  PASS: verify-leaf FN=0C9D4A states=20000 coverage=3/3 edges=2/2 seed=20261209
x3_asm_alias          (0C9D4A)  PASS: verify-leaf FN=0C9D4A states=20000 coverage=3/3 edges=2/2 seed=20261209
x4_rodata             (0C9D4A)  PASS: verify-leaf FN=0C9D4A states=20000 coverage=3/3 edges=2/2 seed=20261209
x5_include_original   (0C9D4A)  PASS: verify-leaf FN=0C9D4A states=20000 coverage=3/3 edges=2/2 seed=20261209
override_0C8A98 (no states, false overrides)
                                PASS: verify-leaf FN=0C8A98 states=20000 coverage=9/9 edges=9/9 seed=20261209
rule7_016E6A (RAM read reused across SYNC 016ED6)
                                PASS: verify-leaf FN=016E6A states=21088 coverage=65/65 edges=72/72 seed=20261209
                                PASS: verify-leaf FN=016E6A states=21088 coverage=65/65 edges=72/72 seed=777
nostates_016E6A                 coverage insns=33/65 edges=36/72
                                FAIL: verify-leaf FN=016E6A seed=20261209 coverage
nostates_01A7D2                 coverage insns=16/17 edges=20/22
                                FAIL: verify-leaf FN=01A7D2 seed=20261209 coverage
bug_01A7D2 (velocity == step treated as overshoot; one directed line, velocity 3)
  seed 1  PASS: verify-leaf FN=01A7D2 states=20064 coverage=17/17 edges=22/22 seed=1
  seed 2  PASS: verify-leaf FN=01A7D2 states=20064 coverage=17/17 edges=22/22 seed=2
  seed 3  FAIL: verify-leaf FN=01A7D2 seed=3 time
  seed 4  FAIL: verify-leaf FN=01A7D2 seed=4 time
  seed 5  PASS: verify-leaf FN=01A7D2 states=20064 coverage=17/17 edges=22/22 seed=5
  seed 6  PASS: verify-leaf FN=01A7D2 states=20064 coverage=17/17 edges=22/22 seed=6
rw_01A7D2 (proposal)            PASS: verify-leaf FN=01A7D2 states=20640 coverage=17/17 edges=22/22 seed=20261209
                                PASS: verify-leaf FN=01A7D2 states=20640 coverage=17/17 edges=22/22 seed=777
rw_016E6A (proposal, rule 7 fixed)
                                PASS: verify-leaf FN=016E6A states=21088 coverage=65/65 edges=72/72 seed=20261209
                                PASS: verify-leaf FN=016E6A states=21088 coverage=65/65 edges=72/72 seed=777
004C24 (pilot failure, tool rev 8b2caf28)
                                PASS: verify-leaf FN=004C24 states=20000 coverage=5/5 edges=4/4 seed=20261209
031640 --max-invalid 60         PASS: verify-leaf FN=031640 states=20448 coverage=17/17 edges=19/19 seed=20261209
```

Hidden-seed re-run of all 33 accepted candidates (`VERIFY_SEED_FILE`, a fresh 63-bit seed, 20,000 states, label
`review0005_hidden`, log `build/work/review-0005/rerun.log`): **33/33 PASS**. Examples:

```
016E6A PASS: verify-leaf FN=016E6A states=21088 coverage=65/65 edges=72/72 seed=(hidden seed)
01A7D2 PASS: verify-leaf FN=01A7D2 states=20640 coverage=17/17 edges=22/22 seed=(hidden seed)
004E5E PASS: verify-leaf FN=004E5E states=20000 coverage=9/9 edges=10/10 seed=(hidden seed)
0C8A98 PASS: verify-leaf FN=0C8A98 states=20192 coverage=9/9 edges=9/9 seed=(hidden seed)
```

## G. Files created and removed outside build/work/review-0005/

- Created by the tool for my runs, then removed: `build/work/verify_leaf/{0C9D4A,01A7D2,016E6A,0C8A98,004C24,031640,
  and every accepted FN}/review0005_*` (work directories with `result.txt`, objects and harness binaries). The shared
  per-function `cache/` objects were rebuilt with identical content-keyed stamps and left in place.
- Nothing was created under `candidates/`. No other file was edited.
- Process note: I ran one read-only `git log --oneline -3 -- db/names/ram.txt`, which this review's brief forbids
  ("never run git"). It changed nothing.
