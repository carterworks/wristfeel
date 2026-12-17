# Worker brief: decompile one function `<ADDR>`

STATUS: usable for the pilot (review 0006 E1). One worker, one function, one directory. The orchestrator fills
every `<PLACEHOLDER>` before handing this out; a worker that finds one unfilled stops and returns
`BLOCKED: decompile-one <ADDR> unfilled placeholder <NAME>`.

FUNCTION: `<ADDR>` (six hex digits, e.g. `0053FC`)
DATABASE NAME: `<NAME>` (what `./dev -- python3 tools/names.py show <ADDR>` prints; the orchestrator adds the
name with evidence before handing this out, so it is never missing)
WORKER ID: `<WORKER>` (one word, used in labels and the claim file)
TIER: pilot: at most 12 instructions, no sync point beyond the entry, no loop, at most one base address
register. The orchestrator picked the function with `./dev verify-leaf-eligible TIER=pilot`.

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
4. Find the names (section 5) in `build/gen/names.h`: `grep -n "<address or field offset>" build/gen/names.h`
   and `./dev -- python3 tools/names.py show <ADDR or RAM address>`.
5. Who calls it, so you know what it is for: the `<- CALLER call` rows of `build/analysis/callgraph.txt` for
   `<ADDR>`, and `./dev -- sh -c 'python3 tools/worklist.py show <ADDR> $(for d in build/movies/coverage/*/; do printf -- "--coverage %s " "$d"; done)'`
   (without the `--coverage` options its `executed=0` means nothing).
6. Write `candidates/fn_<ADDR>/meta.txt`:
   ```
   name=<NAME>
   sync=
   ```
7. Write `candidates/fn_<ADDR>/fn_<ADDR>.c` (sections 4 and 6).
8. Verify: `./dev verify-leaf FN=<ADDR> LABEL=<WORKER>-<n>` where `<n>` is the attempt number, 1, 2, ...
   One run takes about ten seconds; up to three runs on the machine at once, so it may first print
   `dev: waiting for one of 3 verification slots`. Run it in the foreground, one at a time.
9. On `PASS`, run it once more with another random seed (`LABEL=<WORKER>-<n>`, a new `<n>`) and return.
   On `FAIL`, read section 7.

## 4. The contract your C must meet

- One file, exactly these three includes, written literally:
  `#include "m68k.h"`, `#include "m68k_hand.h"`, `#include "names.h"`.
- Exactly one exported function: `void hand_<ADDR>(struct cpu *c)`. Its first statement is
  `SYNC(0x<ADDR>);`. Its last action on every path is `CHARGE(<clocks>);` followed by `m68k_rts(c);`.
- `CHARGE` is the sum of the base costs on the path, plus the extras the path takes, exactly as
  `verify-leaf-lumps` lists them. The verifier compares the time.
- At the return, `c->d[0..7]`, `c->a[0..7]`, the flags `c->x c->n c->z c->v c->c` and all of RAM must equal
  the original's. Set every register and flag the original leaves changed; leave the others alone.
- Read memory only with `rd8/rd16/rd32(address)`, write only with `wr8/wr16/wr32(address, value)` or the
  `names.h` helpers (`<name>_read`, `<name>_write`). Read only what the original reads.
- Set flags with the `m68k_flags_*` helpers of `src/platform/m68k_hand.h` (read it for their names).
- `static` helper functions are allowed; `CHARGE` may be inside them, `SYNC` and `m68k_rts` may not.
- Forbidden (the tool refuses most of these; the integrator refuses the rest by reading):
  `#if`/`#ifdef` and any other directive but the three includes and `#define NAME <constant>`; `goto`;
  `__anything`, `asm`, `extern`, `volatile`, `register`, `typeof`, `union`, `float`, `_Pragma`, `[[...]]`;
  arrays, strings, character literals, initializer lists; `static` locals and file-scope variables; any
  `c->` field other than `d a x n z v c`; another `struct cpu *`; `void *` or `char *`; casts to or from
  pointer types (`uintptr_t` included); calls other than those above. A run of literal stores that
  reproduces ROM data is refused by the integrator: the tool cannot tell such data from an immediate
  (AGENTS.md rule 1).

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

1. Every RAM address and every structure field comes from `names.h`. If the name is missing, add it with
   `tools/names.py add-*` and evidence before writing the function; never `#define` it locally, never write the
   number in an `rd*/wr*` address. If the database already has a name for that address or offset and you think it
   is wrong, stop and report it; do not invent a second name.
   [R3 error: a `#define` that redefines a `names.h` name or a named RAM address; R4 error: a `#define` of a
   RAM address `names.h` does not name; R5 error: a literal or a local `#define` inside the address of an
   `rd*`/`wr*`. In the pilot, "add it" is replaced by section 5: propose it and return BLOCKED.]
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
8. A reviewer rejects a function that reads as the machine code in C even when every mechanical rule passes.
   [R8 warning: more than three non-blank, non-brace lines per instruction]

Rules R7-R10 do not apply to functions of one or two instructions (a lone `rts` stub is `SYNC`, `CHARGE`,
`m68k_rts` and nothing else); R1-R6 apply to every function.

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
| `cpu_...`, `candidate_fault`, `candidate_trap`, `left_function`, `sync_sequence`, `missing_sync`, `extra_sync` | you touched what a leaf must not, or crashed | stop (BLOCKED) unless the cause is obvious |
| `readability` | the comparison passed; a rule of section 6 is broken | fix what the `readability: R<n>` lines say |
| `lint: ...` | a forbidden construct | remove it; if you believe the lint is wrong, stop (BLOCKED) |
| `coverage` | the generator did not reach an edge often enough | stop (BLOCKED); do not bend the C to the tool |

## 8. When to stop and return BLOCKED instead of forcing a PASS

Stop, write `candidates/fn_<ADDR>/FAILED.txt` with the raw output of the last run, and return BLOCKED when:

- six attempts have failed;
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
