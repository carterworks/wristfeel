# Worker brief: fix the findings of review `<NNNN>-<NAME>`

You start with no context beyond this brief.

## Where you are and what to read

Repository: `<REPO-PATH>`. Run every command from there.

Read AGENTS.md first. Then the review itself, `docs/reviews/<NNNN>-<NAME>.md`,
and in it only the findings listed for you: `<FINDINGS>`. Then read the code
each finding names, plus the files around it listed under "Files you own".
Read the check that covers it: `<COVERING-CHECK-SOURCE>`.

## World

WORLD: `<GAME|ORACLE>`, the world the findings live in. `<WORLD-NOTE>`.
Never mix the two: GAME is `src/` plus generated C in `build/gen/`, ORACLE is
`oracle/` and is only linked by tests and tools. `./dev check-game-objects` must
keep ending in `PASS: check-game-objects`.

No interpreter in the game: if a finding asks for behaviour that needs a
fetch-decode-execute loop over ROM or RAM bytes in `src/`, it is wrong; report
that instead of implementing it.

## Files you own

- `<FIX-PATH-1>`
- `<TEST-PATH-1>`

You may not edit any other file, including check scripts, Makefiles, other docs
and the review file itself. A fix that would need to touch another file is
reported, not made.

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

Fix the findings in numeric order, one finding at a time, and keep the evidence
for each. For finding `<F>`:

1. Write or extend the test in `<TEST-PATH-1>` that fails for exactly the reason
   the finding states. Run it and keep the failing output: the failure message
   must name the behaviour the finding describes, not something else.
2. Make the smallest fix in `<FIX-PATH-1>` that addresses the stated cause.
3. Re-run the same check and keep the passing output.
4. Repeat for the next finding, including the evidence, before touching its fix.

A finding without a failing test first is not fixed, it is papered over; the
return has no value without that first red output. If a finding is wrong,
unsafe, or already fixed, do not edit the review: report it with the command
output that proves it and move on to the next finding.

Do not renumber or restate findings, and do not batch several findings into one
test so that a partial fix can look green.

## Do not weaken a check

Never delete, skip, loosen or special-case a check to make it pass. Never edit
an assertion so that it accepts the buggy behaviour the finding describes. If a
check is wrong, report it with the evidence. A red check with an honest report
is a good outcome; a green check that no longer proves anything is not.

## Checks

For every finding, in this shape:

- before: `<FINDING-CHECK-COMMAND>` — it must fail, and the failing line must be
  `<EXPECTED-FAILURE-PATTERN>`;
- after: the same command — last line `PASS: <CHECK-NAME>`, exit status 0.

For the whole task, also run the suite that owns the touched files
(`<SUITE-COMMAND>`), last line `PASS: <SUITE-NAME>`, and `./dev check-game-objects`
if you touched `src/`.

## Return

- one block per finding, in order: the finding number, the command that failed
  before the fix with its failing line, the fix in one sentence, the same
  command passing with its last line;
- the last line of every suite check you ran, quoted raw;
- findings you rejected or could not fix, with the evidence;
- anything you noticed outside your files that the integrator should fix.
