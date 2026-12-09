# DRAFT - do not brief a worker with this yet

This template is a draft until the per-function verifier exists: the check
`<VERIFY-COMMAND>` is a placeholder for a tool that replays captured pre-states
through the translated and the hand-written function and diffs registers, flags,
memory and cycles. Do not hand a worker this brief before that command runs and
prints `PASS: <VERIFIER-NAME>`.

# Worker brief: decompile function `<ADDR>` (`<SYMBOL>`)

You start with no context beyond this brief.

## Where you are and what to read

Repository: `<REPO-PATH>`. Run every command from there.

Read AGENTS.md first. Then `docs/DESIGN.md` sections 5, 6 and 10 (translated
functions, timing, the analysis database), `src/platform/m68k.h` (what
`struct cpu` holds), `src/game/ram_trampoline.c` (the shape and style of
hand-written game code), and the generated C of your function: find it with
`grep -n "void fn_<ADDR>" build/gen/*.c` and read the whole function.

## World

WORLD: GAME. You replace one function that the translator produced with
hand-written C that does the same thing. The oracle is not involved and must not
be: no oracle code, no oracle headers, nothing from `oracle/` in `src/`.

No interpreter in the game: the function is ordinary C. Never decode an opcode
at run time and never read game code bytes as instructions.

Hard rule 1 also applies to what you write: never copy ROM content (graphics,
level data, sound data, tables) into the source. Reading data that lives in the
ROM image through `rd8/rd16/rd32` at run time is fine.

## Files you own

- `src/game/<FILE>.c`
- `src/game/replacements.txt`, only your one line

You may not edit any other file, including other `src/game/` functions, the
platform layer, check scripts, tests, Makefiles and docs. If the function
cannot be decompiled without a change elsewhere, release the claim and report
it instead.

Standing prohibitions:

- no git: never `git add`, `git commit`, `git checkout`, `git stash`,
  `git reset` or `git push`; an integrator commits your work;
- run tools only through `./dev <target>` or `./dev -- <command>`; there is no
  compiler outside the dev shell, and never install anything;
- run one command at a time and read its output before starting the next;
- never use more than `-j4`, never run two heavy builds at once;
- no comments in code unless they explain a non-obvious WHY (a gotcha,
  constraint or workaround); use clear names instead;
- never commit the ROM or anything copied from it, and keep `rom/` and `build/`
  out of git.

## Task

Replace exactly one translated function, `<ADDR>`, by hand-written C, and
nothing else.

1. Claim it first:
   `./dev -- python3 tools/worklist.py claim <ADDR> <WORKER>`.
   If it refuses (unknown function, already replaced, already claimed), stop and
   report the refusal; do not pick another function.
2. Learn what it touches:
   `./dev -- python3 tools/worklist.py show <ADDR>` gives the callers, the
   callees, the ranges and the flags. If a caller or callee has a surprising
   protocol (tail call, dropped return address, pushed return address), read its
   generated C before you write yours.
3. Disassemble it locally. Use a throwaway script under `/tmp` with
   `decode()`/`format_insn()` from `tools/m68k/decode.py`; never write a
   listing into the repository, the log or the return.
4. Write `src/game/<FILE>.c`:

   ```c
   #include "m68k.h"
   #include "bus.h"

   void <SYMBOL>(struct cpu *c)
   {
     ...
   }
   ```

   The signature is fixed: the generated `fn_<ADDR>` becomes a musttail wrapper
   that calls `<SYMBOL>(c)`, so it must be `void <SYMBOL>(struct cpu *c)` with
   external linkage and no other entry point.
5. Add exactly one line to `src/game/replacements.txt`:
   `<ADDR> <SYMBOL>`.
6. Rebuild and verify (see CHECKS). Then delete nothing: the generated C stays a
   build product and is regenerated without the function.

What "the same observable behaviour" means here, all of it:

- every register (`d0-d7`, `a0-a7`), every flag (`x n z v c`), `imask`, `s` and
  `pc` end up with the value the translated version leaves;
- every memory and hardware access happens with the same address, size, value
  and in the same order; 32-bit accesses are two 16-bit accesses, high word
  first; hardware ports are touched through `rd8/rd16/wr8/wr16` in the same
  sequence, because order is observable;
- the same total cycle count is charged, and at the same points: an `INSN(pc,
  cost)` with the same base cost (`m68k_opcode_cycles[opcode] * 7`) and the same
  data-dependent extra wherever the original charged it, so `c->cycles` matches
  at every instruction boundary and at the return;
- the control-flow protocol matches the generated code: `RTS` sets `c->pc` from
  the stack and returns, a call pushes its return address and checks `c->pc`,
  a tail call is `__attribute__((musttail)) return f_<TARGET>(c);`, an indirect
  jump goes through `m68k_jump(c)`, an indirect call checks `c->pc` after it;
- traps keep the same reason string and the same `pc` argument.

Write it readable: name the intent of each block, use the flag helpers in
`m68k.h` rather than raw bit arithmetic, and keep the instruction order of the
original where it is observable. Do not "improve" behaviour: this is a
behaviour-preserving rewrite, not a redesign.

## Do not weaken a check

Never delete, skip, loosen or special-case a check to make it pass, and never
touch `src/game/replacements.txt` other than your own line. If the verifier or a
check is wrong, release the claim and report it with the evidence. A red check
with an honest report is a good outcome; a green check that no longer proves
anything is not.

## Checks

1. `./dev -- python3 tools/worklist.py claim <ADDR> <WORKER>` prints
   `claimed <ADDR> <WORKER> <DATE>`, and `show <ADDR>` then ends in
   `status: claimed by <WORKER> on <DATE>`.
2. `<VERIFY-COMMAND>` — the per-function verifier, which must end in
   `PASS: <VERIFIER-NAME> ...`. This is the decisive check and it does not exist
   yet; when it does, its line goes here.
3. `./dev build` — rebuilds the game with the wrapper calling your function; it
   must end with `PASS: build` (or the make exit status 0, if `build` prints no
   PASS line), and no new warnings from `src/game/<FILE>.c`.
4. `./dev worklist-summary` — the `hand_decompiled` counts must have gone up by
   exactly one function and by the function's bytes, and `open` claims must not
   include `<ADDR>` any more.

## Return

- the claim line from step 1 and the `show` status line;
- the last line of `<VERIFY-COMMAND>` and of `./dev build`, quoted raw;
- the `worklist-summary` line before and after, quoted raw;
- the files you changed and the exact line you added to
  `src/game/replacements.txt`;
- anything you could not preserve exactly, and any callee or caller whose
  behaviour surprised you.
