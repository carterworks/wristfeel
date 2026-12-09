# Worker brief: integrate wave `<NNNN>-<NAME>`

You start with no context beyond this brief.

## Where you are and what to read

Repository: `<REPO-PATH>`. Run every command from there.

Read AGENTS.md first (all ten hard rules apply to you), then `docs/DESIGN.md`
section 2 for the layout, then `logs/<NNNN>-<reference>.log` as the model for
the log you must write, then the wave manifest `<WAVE-FILE>` and the notes of
every item you integrate: `<ITEM-NOTES>`.

## World

WORLD: both, which is exactly why this is the only role allowed to commit. The
game (`src/`, `build/gen/`) and the oracle (`oracle/`, `tests/`) stay apart:
`./dev check-game-objects` must end in `PASS: check-game-objects` before you
commit anything that touches the game, and you never add an oracle object or
library to a game binary.

No interpreter in the game: if an item introduces a fetch-decode-execute loop
over ROM or RAM bytes anywhere in `src/`, reject it instead of committing it.

## Files you own

You own the git index and `logs/<NNNN>-<NAME>.log`. You do not own the wave's
source files; you verify them exactly as the author left them and commit them,
you never fix them (a failure is a `REJECT`, and a fix belongs to a new brief).

Git, and only for this role:

- allowed: `git status`, `git diff`, `git log`, `git add <explicit paths>`,
  `git commit -m "<MESSAGE>"`;
- forbidden: `git add -A`, `git add .`, `git checkout`, `git stash`,
  `git reset`, `git clean`, `git push`, and adding or changing a remote.

Standing prohibitions:

- run tools only through `./dev <target>` or `./dev -- <command>`; there is no
  compiler outside the dev shell, and never install anything;
- run one command at a time and read its output before starting the next;
- never use more than `-j4`, never run two heavy builds at once;
- no comments in code you are forced to touch unless they explain a non-obvious
  WHY; you should not be touching code at all;
- never commit the ROM, graphics, level data, sound data or whole-routine
  disassembly listings, and keep `rom/` and `build/` out of git.

## Task

Integrate every item of wave `<NNNN>-<NAME>` group by group, in this order:

| group | explicit paths | check command | decisive line | commit message |
|---|---|---|---|---|
| `<GROUP-1>` | `<PATH-1>`, `<PATH-2>` | `<CHECK-1>` | `<DECISIVE-1>` | `<MESSAGE-1>` |
| `<GROUP-2>` | `<PATH-3>` | `<CHECK-2>` | `<DECISIVE-2>` | `<MESSAGE-2>` |

For each group:

1. `git status --short` first. If a path outside every group is modified, stop
   and report it; do not add it, do not revert it.
2. Run the check and capture the raw output, starting with the command itself:
   `$ <CHECK-COMMAND> ; echo "exit=$?"`.
3. Confirm the decisive line and `exit=0`. If either is missing, the group is
   `REJECT`; leave the working tree exactly as you found it.
4. `git add <explicit paths>` and `git commit -m "<MESSAGE-N>"`, then write the
   commit hash into the log. Never one commit for two groups.
5. Record one verdict line per wave item: `WAVE <item>: ACCEPT` or
   `WAVE <item>: REJECT <one-line reason>`.

After the last group, verify the tree is clean (`git status --short` prints
nothing) and append a `## RESULT` section: one paragraph, the commit hashes in
order, the verdict lines, and the final line `PASS: <NNNN>-<NAME>`.

Retry rule: when a failure points at a file outside the group (a stale
generated file, a half-finished edit from another worker), re-run that one
command once after the other work settles. If it still fails, `REJECT` the
item, report which file it points at, and go on with the next group. Never
"fix" a file you do not own and never weaken a check to get to green.

## Do not weaken a check

Never delete, skip, loosen or special-case a check or its decisive line to make
a group pass. If a check is wrong, report it with the evidence. A red group with
a `REJECT` verdict is a good outcome; a green check that no longer proves
anything is not.

## Checks

- the per-group commands in the table above, one run each, raw output in the
  log;
- `./dev check-game-objects` before committing anything under `src/` or
  `build/gen/`; decisive line `PASS: check-game-objects ...`, exit 0;
- `git status --short` and `git log --oneline -<N>` at the end, to prove that
  exactly `<N>` commits were made and the tree is clean.

The log is raw: every command line you ran, every output, `exit=`; no summaries
in place of output.

## Return

- the path `logs/<NNNN>-<NAME>.log`;
- the commit hashes in order with their messages;
- every `WAVE <item>: ACCEPT|REJECT ...` line;
- the last line of the log, `PASS: <NNNN>-<NAME>`;
- anything you rejected, and the file or check it pointed at.
