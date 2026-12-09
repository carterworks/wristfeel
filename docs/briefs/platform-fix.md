# Worker brief: platform divergence `<DIVERGENCE>`

You start with no context beyond this brief.

## Where you are and what to read

Repository: `<REPO-PATH>`. Run every command from there.

Read AGENTS.md first. Then `docs/DESIGN.md` sections 6, 7, 8 and 11 (timing,
the platform layer, run directories and comparison, verification layers), then
the specification you are implementing against, `docs/hw/<SPEC>.md`, then the
code and tests named under "Files you own".

## World

WORLD: GAME, `src/platform/`. Its reference is ORACLE (`build/oracle/refemu`,
the Genesis Plus GX tree). Licence rule for this task, no exceptions:

- if you edit `src/platform/`, you must NOT read the reference emulator's
  source. You work from `docs/hw/<SPEC>.md`, the unit tests in `tests/platform/`
  and black-box comparison (`./dev compare-rig`, the run directories);
- if you do read the reference source, your task is to write specifications in
  `docs/hw/<SPEC>.md` only, and you may not edit `src/platform/` at all.

Never copy code or data from the reference into this repository, and never move
code between the two worlds. `./dev check-game-objects` must keep ending in
`PASS: check-game-objects`.

No interpreter in the game: `src/` is ahead-of-time code and platform behaviour
is modelled directly. Never write a fetch-decode-execute loop over ROM or RAM
bytes in `src/`.

## Files you own

- `src/platform/<FILE>.c`
- `tests/platform/<TEST>.c`

You may not edit any other file, including check scripts, Makefiles, other docs
and `docs/hw/` (if the spec is wrong, report it). If a fix belongs in a file you
do not own, report it instead.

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

`<SYMPTOM>`: on movie `<MOVIE>` the platform layer diverges from the reference
from frame `<FIRST-FRAME>` on, in `<COLUMNS>` (game RAM, VRAM, CRAM, VSRAM,
registers or the frame buffer).

1. Evidence before fixing. Reproduce the divergence and keep the raw output:
   `./dev compare-rig`, and `python3 tools/compare_runs.py build/ref/<MOVIE>
   build/rig/<MOVIE> --require <COLUMNS>`. Write down the first differing frame
   and the smallest state difference you can find in
   `build/ref/<MOVIE>/state/` and `build/rig/<MOVIE>/state/` — never the whole
   dump, just the fields that differ.
2. Unit test first. Add the smallest case to `tests/platform/<TEST>.c` that
   fails for the behaviour in `docs/hw/<SPEC>.md`, run it, keep the failing
   line. `<EXPECTED-FAILURE>`.
3. Fix `src/platform/<FILE>.c` to the specification. The unit test and the
   specification decide; the reference is only a witness you compare against.
4. Re-run the unit test, then `./dev compare-rig`, and keep both outputs. State
   the before and after comparison lines side by side: before
   `<COLUMN>: compared=<N> equal=<N> first_diff=<FRAME>`, after the same line
   with fewer differences, ideally `first_diff=-`.

If the comparison still differs in a column your fix cannot explain, report it;
do not widen the fix into files you do not own.

## Do not weaken a check

Never delete, skip, loosen or special-case a check or a unit case to make it
pass, and never make a comparison ignore a column to hide the divergence. If the
specification is wrong, report it with the evidence. A red check with an honest
report is a good outcome; a green check that no longer proves anything is not.

## Checks

1. `./dev check-platform-<AREA>` — decisive line `PASS: check-platform-<AREA>`,
   exit status 0. This is the unit test you added to.
2. `./dev compare-rig` — per-column lines
   `<column>: compared=<N> equal=<N> first_diff=<FRAME|->` for every movie, and
   the last line `PASS: compare-rig (report only)`. "report only" means the
   target does not fail on differences: you must read the columns and quote the
   ones you changed.
3. `./dev check-game-objects` if you built the game — last line
   `PASS: check-game-objects ...`, exit status 0.

## Return

- the evidence from before the fix: the command, the first differing frame, the
  differing fields, the failing unit line;
- the fix in two sentences, with the specification section that justifies it;
- the before and after comparison lines for `<COLUMNS>`, quoted raw;
- the last line of every check you ran;
- what still differs and why it is outside this brief;
- anything you noticed outside your files that the integrator should fix.
