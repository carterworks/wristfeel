# Worker brief: decompile one function `<ADDR>`

STATUS: usable for the pilot (review 0006 E1). One worker, one function, one directory. The orchestrator fills
every `<PLACEHOLDER>` before handing this out; a worker that finds one unfilled stops and returns
`BLOCKED: decompile-one <ADDR> unfilled placeholder <NAME>`.

FUNCTION: `<ADDR>` (six hex digits, e.g. `0053FC`)
DATABASE NAME: `<NAME>` (what `./dev -- python3 tools/names.py show <ADDR>` prints; the orchestrator adds the
name with evidence before handing this out, so it is never missing)
WORKER ID: `<WORKER>` = `w<ADDR><letter>`, unique per task (`w01045Aa`; a re-issue is `w01045Ab`). Every label is
`<WORKER>-<n>` and is never reused. A re-issued task appends its own line to `CLAIM.txt`.
TIER: pilot: at most 12 instructions, no sync point beyond the entry, no loop, at most one base address
register, and no data access that may reach the hardware (`hw=no` in `build/gen/liveness.txt`; a function whose
accesses are `unknown` counts as hardware). The orchestrator picked the function with
`./dev verify-leaf-eligible TIER=pilot`.
MODE: `<MODE>`, `exact` or `live`. In `live` mode the orchestrator passes `LIVE=1` and the verifier compares only
the registers and flags a caller can read after the return (section 4).

You write C that does what the translated function does, in a way a person reads at a glance. You are not
trusted with 68000 semantics: the leaf verifier decides whether your C is right, and the readability rules
decide whether it reads well. You never decide either yourself.

## 1. Rules that override everything below

Read `AGENTS.md`; every rule binds you. In particular:

- Run every tool as `./dev <target>` or `./dev -- <command>`. Never install anything.
- No git at all (no `git add`, `commit`, `checkout`, `stash`, `reset`, `push`).
- Never run `./dev translate`, `./dev build`, `./dev clean`, `./dev test`, `./dev hand-accept` or
  `./dev check-verify-leaf`.
- Never commit, copy or paste ROM bytes or listings of the original anywhere.

## 2. Files you own

- `candidates/fn_<ADDR>/`: `fn_<ADDR>.c`, `meta.txt`, `CLAIM.txt`, and on failure `FAILED.txt`. Nothing else
  in it (no `.h`, no second `.c`).
- `build/work/<WORKER>/`: your scratch.
- The verifier writes its own output under `build/work/verify_leaf/<ADDR>/<WORKER>-<n>/` when you pass
  `LABEL=<WORKER>-<n>`.

Everything else is read-only for you, including `db/names/` (section 5), `tools/`, `tests/`, `src/`, `mk/`,
other candidates and other workers' scratch. A problem in a tool is reported, never worked around.

## 3. Commands, in this order

1. Claim. `mkdir candidates/fn_<ADDR>` and then write `candidates/fn_<ADDR>/CLAIM.txt` holding
   `<WORKER> <YYYY-MM-DD>`. If `mkdir` fails because the directory exists, or `src/game/hand/fn_<ADDR>/`
   exists, stop: return `BLOCKED: decompile-one <ADDR> already claimed or shipped`. `mkdir` is the only
   claim; do not run `tools/worklist.py claim`.
2. Read the function's costs and instructions:
   `./dev verify-leaf-lumps FN=<ADDR> LABEL=<WORKER>-lumps`
   It prints every instruction with its base cost and its extra cost, and a `suggest SYNC=` line that must be
   empty for this tier (if it is not, stop with BLOCKED).
3. Read the translated body, the C the translator wrote:
   `grep -n "void fn_<ADDR>" build/gen/gen_*.c`
   then open that file at that line (the exact translation's `fn_<ADDR>` is the translated body). If the function is
   already shipped, run `./dev decomp` if needed and read its `fn_<ADDR>` one-line shim and `orig_<ADDR>` body in
   `build/gen-decomp/gen_*.c` (`grep -n "orig_<ADDR>\|void fn_<ADDR>" build/gen-decomp/gen_*.c`). Read it to learn
   what the function reads, writes and computes; never copy it.
4. Find the names (section 5). For a RAM address A:

   (a) `grep -in "0x<A>u" build/gen/names.h`.

   (b) If that finds nothing, A is inside a larger variable. `grep -in "0x<A without its last digit>" build/gen/names.h`
   lists the nearby variables; take the one whose `<var>_size` covers A.

   (c) `grep -n "define <var>_layout_" build/gen/names.h` lists its fields; the one whose offset equals
   A − `<var>` is your name. Call it as `<var>_layout_<field>_write(<var>, value)`. Example: FFEA72 is inside
   `hint_trampoline` (0xFFEA70u, size 6), offset 2 is `hint_trampoline_layout_target`, so the call is
   `hint_trampoline_layout_target_write(hint_trampoline, handler)`.

   A field of an object is `grep -n "define <struct>_.* 0x<offset>$" build/gen/names.h`. Only when all of these
   find nothing is the name missing.
5. Who calls it, so you know what it is for: the `<- CALLER call` rows of `build/analysis/callgraph.txt` for
   `<ADDR>`.
6. Write `candidates/fn_<ADDR>/meta.txt`:
   ```
   name=<NAME>
   sync=
   mode=<MODE>
   ```
   (`mode=` only when MODE is `live`; the verifier refuses a `meta.txt` whose `mode=` disagrees with `LIVE`.)
7. Write `candidates/fn_<ADDR>/fn_<ADDR>.c` (sections 4 and 6).
8. Verify: `./dev verify-leaf FN=<ADDR> LABEL=<WORKER>-<n>` where `<n>` is the attempt number, 1, 2, ...
   In `live` mode add `LIVE=1`. One run takes 20 to 45 seconds, plus any wait for a slot; up to three runs on the
   machine at once, so it may first print `dev: waiting for one of 3 verification slots`. Run it in the
   foreground, one at a time, with a timeout of at least 10 minutes.
9. On `PASS`, run it once more with another random seed (`LABEL=<WORKER>-<n>`, a new `<n>`) and return.
   On `FAIL`, read section 7.

## 4. The contract your C must meet

- One file, exactly these three includes, written literally:
  `#include "m68k.h"`, `#include "m68k_hand.h"`, `#include "names.h"`.
- Exactly one exported function: `void hand_<ADDR>(struct cpu *c)`. Its first statement is
  `SYNC(0x<ADDR>);`. Its last action on every path is `CHARGE(<clocks>);` followed by `m68k_rts(c);`,
  or at a direct jump-out exit `CHARGE(<clocks>); m68k_jump_to(c, 0x<TARGET>, 0x<EXIT SITE>);` (section 4a),
  or at a computed-jump exit `CHARGE(<clocks>); m68k_jump_to(c, <target expression>, 0x<JMP SITE>);`
  (section 4b).
- `CHARGE` is the sum of the base costs on the path, plus the extras the path takes, exactly as
  `verify-leaf-lumps` lists them. The verifier compares the time.
- At the return, `c->d[0..7]`, `c->a[0..7]`, the flags `c->x c->n c->z c->v c->c` and all of RAM must equal
  the original's. Set every register and flag the original leaves changed; leave the others alone.
  In `live` mode only the outputs `build/gen/liveness.txt` lists as live for `<ADDR>` are compared (the
  verifier prints them as `live=`); RAM and time are compared as always. Do not set a dead flag or register.
- Read memory only with `rd8/rd16/rd32(address)`, write only with `wr8/wr16/wr32(address, value)` or the
  `names.h` helpers (`<name>_read`, `<name>_write`). Read only what the original reads.
- Set flags with one `m68k_flags_*` call per exit, for the last instruction that sets N/Z/V/C
  (`src/platform/m68k_hand.h` lists them). When the original leaves a flag that no helper models, assign that one
  field directly after the helper call, from values, with a one-line why-comment. Examples: X kept from an earlier
  shift or subtract (`c->x = …;`), or Z from the old bit of `bset`/`bclr`/`bchg`/`btst`
  (`c->z = (old & BIT) == 0;`). Never compute a flag from another flag field.
- `static` helper functions are allowed; `CHARGE` may be inside them, `SYNC` and `m68k_rts` may not.
- Forbidden (the tool refuses most of these; the integrator refuses the rest by reading):
  `#if`/`#ifdef` and any other directive but the three includes and `#define NAME <constant>`; `goto`;
  `__anything`, `asm`, `extern`, `volatile`, `register`, `typeof`, `union`, `float`, `_Pragma`, `[[...]]`;
  arrays, strings, character literals, initializer lists; `static` locals and file-scope variables; any
  `c->` field other than `d a x n z v c`; another `struct cpu *`; `void *` or `char *`; casts to or from
  pointer types (`uintptr_t` included); calls other than those above; a static helper that only wraps one
  `rd*`/`wr*` with an offset parameter (a missing field is a `NAME-PROPOSAL kind=field`: when R5 refuses
  `object + 4`, the fix is a name, never a helper). A run of literal stores that
  reproduces ROM data is refused by the integrator: the tool cannot tell such data from an immediate
  (AGENTS.md rule 1).

## 4a. Jump-out exits (rung 1a)

When the original's last action on a path is not `rts` but a direct jump or branch to another
function's entry, or falling into the next function, end that path with

```c
  CHARGE(<sum of the path's costs>);
  m68k_jump_to(c, 0x<TARGET>, 0x<EXIT SITE>);
```

`<TARGET>` is the destination function entry and `<EXIT SITE>` is the address of the instruction that
transfers or falls out; both are literals. The target must be one of the function's own analysed exit
targets. `R-C-PAGE-3.md:11` states: "rung 1a admits the jump-out form, with the target restricted to
the function's own analysed exit targets". The exit's clock is the sum of flushed and pending charge on
that path, exactly like a sync point; charges may be lumped before the jump as long as the sum matches.
At the jump out every register, flag, RAM byte and the exit kind/target are compared in full; flags are
not excused because the target overwrites them.

Do not call `m68k_jump` or `m68k_call`, and do not name any `fn_` or `hand_` function: the lint refuses
them. `R-C-READING-2.md:139` describes the event: "- the candidate's `m68k_jump` (:557-561) becomes an
exit event when `c->pc` is an analysed target, "left" otherwise;".

Failure lines at a jump out:

| last line ends with | what it means | what to do |
|---|---|---|
| `exit_kind` | the hand path returned where the original jumped out (or jumped out where it returned), or took a conditional exit on the wrong condition | compare the path conditions and whether the original returns or leaves; paths use `m68k_rts` for return, `m68k_jump_to` for jump-out |
| `exit_target` | same exit kind, wrong destination entry | use the exact target from the original exit |
| `left_function` | the hand body jumped to a target that is not one of the function's analysed exit targets | use the analysed target; do not invent a destination |
| `static check: jump-out target ... is not an entry in the function table` | the literal target is not a function entry at all | fix the target literal; this fails before any state runs |
| `lint: ... m68k_jump_to target ... is not an exit target` or `... origin ... is not the exit site` | the target is not the function's exit target or the third argument is not that exit's instruction address | fix the target/origin literals |
| `ram` or `register_...` at the exit | memory or a register differs at the jump out | compare the state at the exit; a stack word or `a7` count too |

## 4b. Computed jumps (rung 1a-ii)

When the original's exit is a computed jump (`jmp (aN)` or `jmp (d16,pc,Xn.w)` at a
jump-indirect site), the hand body computes the destination itself and ends that path with

```c
  CHARGE(<sum of the path's costs>);
  m68k_jump_to(c, target, 0x<JMP SITE>);
```

where `target` is an integer expression with the original's sign extension and 24-bit mask,
and `<JMP SITE>` is the literal address of the `jmp` instruction (the analysed computed-jump
site). A literal target is also accepted if it is in the recovered target set where one exists.
`R-C-READING-2.md:185-186` states the check: "The target is the computed value. The table check
becomes "equal to the original's target", which in the game traps the same way, plus
membership in the recovered target set where one exists." The target is never run: the verifier
compares your computed target with the original's target (if both are outside the function
table they trap the same way in the game), plus every register, flag, RAM byte and the clock
sum at the exit. Do not replace the computed jump with a direct jump to one table entry, do
not call `m68k_jump` or `m68k_call`, do not name any `fn_` or `hand_` function, and do not
write a C `switch` that calls targets; the lint and comparison refuse them.

One short worked shape (not a whole routine; the constants and registers are the function's
own):

```c
  SYNC(0x035822);
  c->a[1] = 0xFFFFC000u;
  wr8(object_draw_enable, 0);
  uint32_t state = rd8(c->a[0] + object_slot_state);
  uint32_t index = ((state & 0x7Fu) * 4u) & 0xFFFFu;
  c->d[0] = (c->d[0] & 0xFFFF0000u) | index;
  /* set the flags the original's last flag-setting instruction leaves */
  uint32_t target =
      (0x0003583Cu + (uint32_t)(int32_t)(int16_t)index) & 0xFFFFFFu;
  CHARGE(112 + 56 + 84 + 56 + 28 + 28 + 98);
  m68k_jump_to(c, target, 0x035838);
```

A jump-table body's PASS line must show every recovered table entry was taken:
`jump_targets=14/14` (the number of recovered targets seen over the number the function's
computed-jump site has). Every computed-jump function on the eligible list can reach every
recovered table entry: the verifier adds a derived directed index state for each recovered
`(site,target)` pair, built statically from the table and the original's index computation,
runs it exactly like a random state, and still requires every pair seen. Functions for which
that static derivation cannot produce every target are refused from the eligible list with
`jump targets not reachable by the generator at <SITE>: <why>`. Random states stay in the
same number; the directed states are added, never substituted. The `jump_targets` field is
added to every PASS line (`0/0` when there is no computed jump). Failure lines at a
computed jump:

| last line ends with | what it means | what to do |
|---|---|---|
| `exit_target` | your computed target differs from the original's target for some state (wrong table index on an entry, wrong base, or a direct literal target where the original computes) | recompute the index, base and sign extension exactly as the original does; keep the target a computed expression unless it is the one literal entry in the recovered set |
| `exit_kind` | your body returned or jumped directly where the original computed, or did something else on a value outside the recovered set | use `m68k_jump_to(c, target, 0x<JMP SITE>)` on every original exit path; do not clamp or return for values outside the table |
| `register_...` or `time` at the exit | a register or the clock sum differs at the computed jump | compare the state and `CHARGE` sum on every path; the target is still compared in full |
| `coverage` with `uncovered jump target` | even the random states plus the derived directed index states did not take every recovered table entry (an eligible function's derivation should cover all entries, so this means the body disagrees with the original's exit on the surviving state or the verifier has a bug) | check the exit target expression and report the uncovered target with the function address; do not edit the table |
| `lint: ... m68k_jump_to target ... is not an integer literal because the original jumps directly` | computed expression used at a direct jump site | at a direct exit use a literal target; computed expressions are only for computed-jump sites |
| `lint: ... m68k_jump_to target ... is not in the recovered target set` | literal target outside the recovered table set | use the computed expression or a target in the recovered set |
| `lint: ... m68k_jump ...`, `fn_`/`hand_` names, or `switch` calling targets | raw helper or forbidden dispatch | use `m68k_jump_to` with the computed target expression and the literal site |

## 5. Names

- Every RAM address and every structure field you use comes from `build/gen/names.h`: an address name like
  `hud_flags` (a value `0xFFE579u`), a field name like `object_slot_position_x` (an offset `0x20`) used as
  `rd16(object + object_slot_position_x)`, or a helper like `sound_channel_gate_write(channel, 0)`.
- A plain constant of the function (a step, a count, a bit mask) may be a local `#define` with a name that
  says what it means (`#define MATCH_DISTANCE 0x20`).
- In the pilot you do NOT edit `db/names/` and you do not run `tools/names.py add-*`, `rename` or `remove`.
  `tools/names.py` has no proposal command, so when a name is missing you stop and propose it in your
  return, one line per name:
  ```
  NAME-PROPOSAL kind=<var|field|rom|func> at=<RAM address, struct+offset, ROM address or ADDR> name=<name> size=<1|2|4|-> evidence="<six-digit addresses and what they do with it>"
  ```
  and return `BLOCKED: decompile-one <ADDR> missing names (see NAME-PROPOSAL lines)`. The orchestrator adds
  the names with `tools/names.py` and hands the function out again.
- If `names.h` already has a name for an address or offset and you think the name is wrong, do not invent a
  second one: return `BLOCKED: decompile-one <ADDR> name conflict <name>` with your evidence.

## 6. The readability bar (review 0006 C3, word for word), and the rule ids the tool checks

The verifier applies the rules marked "error" mechanically: a run whose comparison passes but breaks one ends
`FAIL: verify-leaf FN=<ADDR> seed=... readability`, with one `readability: R<n> error: ...` line per break
above it. The "warning" rules are printed for the integrator; the rest is read by a person.

1. Every RAM address and every structure field comes from `names.h`. If the name is missing, stop and propose
   it (section 5); never `#define` it locally, never write the number in an `rd*/wr*` address. If the database already has a name for that address or offset and you think it
   is wrong, stop and report it; do not invent a second name.
   [R3 error: a `#define` that redefines a `names.h` name or a named RAM address; R4 error: a `#define` of a
   RAM address `names.h` does not name; R5 error: a literal or a local `#define` inside the address of an
   `rd*`/`wr*`.]
2. `#define` only plain constants of this function (a step, a count, a bit mask) with a name that says what they
   mean. Never redefine a `names.h` name in another case. [R3 error; the meaning of the name is read by a person]
3. No `goto`. Write `if`/`else`, early `return` and loops that follow the logic, not the branch order.
   [R1 error: any `goto`]
4. Never branch on `c->x`, `c->n`, `c->z`, `c->v`, `c->c`. Compare the values. Set the flags once, right before
   the next `SYNC` or `m68k_rts`, with one `m68k_flags_*` call per exit (two at most).
   [R6 error: an `if`/`while`/`for`/`switch` or `?:` condition that reads a flag field, a local copied from
   one, or an `m68k_cc_*`/`m68k_get_ccr`/`m68k_get_sr` call; R10 error: more than 2 x (exits + SYNCs)
   `m68k_flags_*` calls, for functions over 2 instructions]
5. Locals are named for what they hold (`velocity`, `channel`, `remaining`), never `d0` or `a1`. Read a register
   into a named local at the top; write the result registers once, at the end.
   [R2 error: any identifier named `d0`-`d7` or `a0`-`a7`]
6. Time: one `CHARGE` per exit path (plus one per loop iteration), as a positive sum of the path's costs; no
   per-instruction `CHARGE`, no `- 14` adjustments.
   [R7 warning: a `CHARGE` argument that subtracts a number; R9 warning: more `CHARGE` calls than
   exits + SYNCs + 2]
7. Comments only for a why (an X flag that survives, a lump split for the 1120-clock cap).
   A comment states a fact about the game. A state the verifier generated (a stack pointer inside a queue) is not
   a game fact. If the code matches the original only for such a state, say "as the original does" and stop
   there.
8. A reviewer rejects a function that reads as the machine code in C even when every mechanical rule passes.
   [R8 warning: more than three non-blank, non-brace lines per instruction]
9. Numbers come from the translated body or a small generic set, or one step from them (t +- 1, a difference
   of two literals, a small product below 65536); sums and two-step values are refused. Do not test an input
   against a constant the original never uses. [R11 error: a literal (including a local `#define` value) not in
   the generic set and not derived from a translated-body literal; instruction addresses and labels do not
   count, while cycle costs count only as themselves; `SYNC`/`CHARGE` arguments and small shift counts are exempt. R11 is a lint against mistyped or
   invented numbers, not a proof: a number can also be written as an expression of allowed numbers.]

Rules R7-R10 do not apply to functions of one or two instructions (a lone `rts` stub is `SYNC`, `CHARGE`,
`m68k_rts` and nothing else); R1-R6 and R11 apply to every function.

### Worked example: readable C

This is the C of `031640` `object_within_target_box` after review 0006 rewrote it; it passes the verifier and
every rule above. Note what is not there: no `c->n ^ c->v`, no flag call per instruction, no `CHARGE` per
instruction, no duplicated X/Y block, no local names for fields `names.h` has.

```c
#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define MATCH_DISTANCE 0x20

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

A complete file of pilot size, `01045A` as shipped: the three includes, `SYNC`, named locals, one helper flag
call plus one direct Z with its why, two exits each with a `CHARGE` sum, and `m68k_rts`.

```c
#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

#define BLINK_BIT 0x02

void hand_01045A(struct cpu *c)
{
  SYNC(0x01045A);

  uint32_t object = c->a[0];
  uint16_t blink_mask = object_slot_blink_mask_read(object);
  uint16_t blink_frame = (uint16_t)(frame_counter_read() & blink_mask);
  c->d[0] = (c->d[0] & 0xFFFF0000u) | blink_mask;
  c->d[1] = (c->d[1] & 0xFFFF0000u) | blink_frame;
  m68k_flags_logic16(c, blink_frame);

  uint8_t slot_flags = object_slot_flags_read(object);
  /* bset/bclr set Z from the bit's old value, which the logic helper cannot express; N stays from the and. */
  c->z = (uint8_t)((slot_flags & BLINK_BIT) == 0);
  if (blink_frame == 0) {
    object_slot_flags_write(object, (uint8_t)(slot_flags & ~BLINK_BIT));
    CHARGE(84 + 84 + 28 + 70 + 140 + 112);
  } else {
    object_slot_flags_write(object, (uint8_t)(slot_flags | BLINK_BIT));
    CHARGE(84 + 84 + 28 + 56 + 140 + 70 + 112);
  }
  m68k_rts(c);
}
```

A small one, `0C9D78`, of the size you will get: three stores through `names.h`, one flag call, one
`CHARGE`.

```c
void hand_0C9D78(struct cpu *c)
{
  SYNC(0x0C9D78);

  uint32_t channel = c->a[5];
  uint8_t staccato = rd8(c->a[4]);
  c->a[4] += 1;
  wr8(channel + sound_channel_staccato, staccato);
  sound_channel_gate_write(channel, 0);
  sound_channel_gate_reload_write(channel, 0);
  m68k_flags_move8(c, 0);

  CHARGE(70 + 4 * 112);
  m68k_rts(c);
}
```

## 7. When it fails: what a retry looks like

The last line names the reason. Above it, for a comparison failure, the verifier prints the failing state:
the registers before the call, and what differs where (a register, a flag, a RAM byte, the time). The seed of
your own runs is random and shown, so you can replay a failure exactly with
`./dev verify-leaf FN=<ADDR> VERIFY_SEED=<the seed it printed> LABEL=<WORKER>-<n>`. The acceptance seed is
hidden and never shown to you; you do not need it.

| last line ends with | what it means | what to do |
|---|---|---|
| `register_d0` (or another register) | a register differs at the return | compare your C with the body on the printed input |
| `flag_n`, `flag_c`, ... | a flag differs | the `m68k_flags_*` call at the exit is for the wrong operation, size or value |
| `ram` | a RAM byte differs | a store is missing, extra, the wrong size or the wrong address |
| `time` | `CHARGE` differs from the original's clocks on that path | recount from `verify-leaf-lumps` |
| `extra_read` | you read memory the original does not read | read only what the original reads |
| `exit_kind`, `exit_target`, `left_function` | the exit does not match the original's jump-out, or jumps to a target that is not an analysed exit target | see sections 4a and 4b |
| `cpu_...`, `candidate_fault`, `candidate_trap`, `sync_sequence`, `missing_sync`, `extra_sync` | you touched what a leaf must not, or crashed | stop (BLOCKED) unless the cause is obvious |
| `readability` | the comparison passed; a rule of section 6 is broken | fix what the `readability: R<n>` lines say |
| `readability` with `R11 error: the number ... does not appear in the translated body` | a literal is not in the translated body or the allowed generic/one-step derived set (sums and two-step values are refused) | use a generic or derived number; never compare an input with a new constant |
| `lint: ...` | a forbidden construct | remove it; if you believe the lint is wrong, stop (BLOCKED) |
| `coverage` | the generator did not reach an edge often enough | stop (BLOCKED); do not bend the C to the tool |
| `hardware: ... may access C00000-DFFFFF` | the function may touch the video or sound hardware; it is outside this tier | stop (BLOCKED) |

## 8. When to stop and return BLOCKED instead of forcing a PASS

Stop, write `candidates/fn_<ADDR>/FAILED.txt` with the raw output of the last run, and return BLOCKED when:

- six attempts have failed (the one limit for this tier; a task text that names another number is wrong);
- a name is missing or conflicts (section 5);
- the failure is `coverage`, a `lint` message you believe is wrong, a harness abort, or anything you do not
  understand;
- passing would need any of: a value test that is not in the original (`if (x == 0x1234)`), a different
  `meta.txt` `sync=`, a `states.txt`, a constant copied from ROM, or reading RAM the original does not read.

A forced PASS is found: the integrator re-runs your function with a hidden seed at 200,000 states and reads
the C. Never add a `states.txt` (it does not count for coverage) and never change anything outside your
files.

## 9. Return

Exactly this, nothing after the last line:

```
function <ADDR> <NAME> insns=<n> lines=<non-blank lines of fn_<ADDR>.c>
attempt 1: <raw last line of verify-leaf>
attempt 2: <raw last line of verify-leaf>
...
second seed: <raw last line of the extra PASS run, if any>
NAME-PROPOSAL ... (only if any)
<one sentence: what the function does, with the caller address that shows it>
PASS: decompile-one <ADDR> attempts=<n>
```

The last line is one of `PASS: decompile-one <ADDR> attempts=<n>` (the last run and the second-seed run both
`PASS`), `FAIL: decompile-one <ADDR> <reason>` (you stopped with a failing candidate and no reason to block),
or `BLOCKED: decompile-one <ADDR> <reason>`.
