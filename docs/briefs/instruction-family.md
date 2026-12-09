# Worker brief: instruction family `<FAMILY>`

You start with no context beyond this brief.

## Where you are and what to read

Repository: `<REPO-PATH>`. Run every command from there.

Read AGENTS.md first. Then:

- `docs/translator.md` in full: sections 2-7 are the emitter contract, section
  6 is the cycle table, sections 9-10 are the family table and the oracle's
  flag corners;
- `tools/m68k/emit.py`: `Ctx`, the effective-address helpers, the flag helpers,
  `Flow`;
- `tools/m68k/decode.py`: the op names the decoder produces, `Insn`,
  `format_insn`;
- `tools/m68k/families/__init__.py`: `FAMILY_OF`, `coverage_cases`;
- `tools/m68k/families/<FAMILY>.py`: the file you are changing;
- `tools/difftest_gen.py`: how covered shapes are judged.

## World

WORLD: GAME tools. `tools/m68k/` turns decoded 68000 instructions into the C in
`build/gen/` that is compiled into the game. The truth it is checked against is
Musashi in `oracle/difftest/`, which is ORACLE code: you never copy it, you
never include it from `src/` or `tools/m68k/`, and nothing moves between the two
worlds.

No interpreter in the game: code is translated ahead of time. Never leave opcode
decoding to run time in emitted C, and never write a fetch-decode-execute loop
over ROM or RAM bytes anywhere in `src/`.

## Files you own

- `tools/m68k/families/<FAMILY>.py`
- `tools/m68k/families/__init__.py`, only when the family is new and it needs
  its name in `FAMILY_OF`
- `docs/translator.md`, only your family's row in section 9 and its notes in
  section 10

You may not edit any other file, including check scripts, tests, Makefiles and
other docs. If a fix belongs in a file you do not own, report it instead.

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

Add or repair the emitters for `<OP-LIST>` in
`tools/m68k/families/<FAMILY>.py`. What is wrong or missing today:
`<CURRENT-PROBLEM>`.

- register each op with `@op(...)` using the op names `decode.py` emits;
- use only `Ctx`, the EA helpers, the flag helpers and `Flow`; emitted C never
  contains `return`, `goto`, `c->pc = ...` or a label;
- charge data-dependent extra cycles with `ctx.add_cycles(...)` only where
  `docs/translator.md` section 6 says the instruction adds them, and leave the
  fixed part to the opcode table;
- provide `cases(rng)`: use `coverage_cases` unless the instruction has an
  extension word that is not an operand (assert the exact duration, register
  mask or displacement yourself);
- match Musashi, including the undefined flag corners listed in section 10;
  where the manual is silent, the oracle wins and you write down what you
  matched.

Shapes known to be awkward here: `<HARD-SHAPES>`. Report anything you could not
cover instead of hiding it.

## Do not weaken a check

Never delete, skip, loosen or special-case a check, a case, or an audit rule to
make it pass. If a check is wrong, report it with the evidence. Ending with a
red check and an honest report is a good outcome; a green check that no longer
proves anything is not.

## Checks

Run each in turn, keep the raw output.

1. `./dev difftest FAMILY=<FAMILY> CYCLES=1`
   decisive lines above the last one:
   `family <FAMILY>: cases=<N> failed=0 skipped_states=<N>`,
   `total: cases=<N> failed=0`,
   `SUMMARY family=<FAMILY> ... case_fail=0 cycles_checked=1 ...`;
   the last line must be `PASS: difftest`.
2. `./dev -- python3 tools/difftest_gen.py --audit`
   decisive line for your family:
   `family <FAMILY>: shapes=<N> covered=<N> missing=0 a7_variants_missing=0`,
   exit status 0.
3. `./dev -- python3 tools/difftest_gen.py --list`
   decisive line: `<FAMILY> ops=<N> implemented=<N> cases=<N>`.

Regression: `./dev check-translate` must still end in `PASS: check-translate
functions=<N> instructions=<N> untranslated=<N>`. If it fails for a reason that
has nothing to do with your family, say so and show the output; do not edit the
translator to hide it.

## Return

- the files you changed, one line each;
- the last lines of all three checks above, quoted raw;
- every op and shape you added, and every shape you deliberately left out and
  why;
- the `--list` and `--audit` lines for your family;
- anything you noticed outside your files that the integrator should fix.
