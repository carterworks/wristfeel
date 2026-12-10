# Worker briefs

A brief is the whole context its worker gets. Fill in every `<PLACEHOLDER>` and
leave the rest alone; a worker that has to guess is a bug in the brief.

## One worker, one task

One brief gives one worker one task and the exact list of files it may edit.
A task is a component or a cluster owned end to end (decompilation: ten to
twenty related leaf functions or one small subsystem per task), never two
unrelated changes.

Every brief carries:

- the files the worker owns and the files it must leave alone; a fix outside
  its files is reported, not made;
- a check command whose last line is `PASS: <name>`, plus the decisive lines
  above it that actually prove the change;
- the return format, so the orchestrator does not have to ask.

## The author does not verify or commit

The author never verifies or commits its own work. A reviewer checks it against
the findings, and an integrator runs the checks, writes
`logs/<NNNN>-<name>.log` and makes the commit (`integrator.md`). The author's
word is never the evidence: raw command output or nothing.

## Templates

| file | what it briefs |
|---|---|
| `instruction-family.md` | add or fix one instruction family's emitters |
| `integrator.md` | verify, log and commit a wave of tasks |
| `review-fix.md` | fix numbered findings of a review |
| `platform-fix.md` | fix one platform divergence from the reference |
| `decompile-cluster.md` | strong tier: decompile a cluster of leaf functions with `./dev verify-leaf`, names included |
| `decompile-one-function.md` | weak tier: one function, one address, no names database edits, a fixed return format |
| `integrate-candidates.md` | accept or reject decompiled candidates: `hand-accept-batch` with a hidden seed, reading, `check-hand` |

Decompile tiers (review 0006): pick functions with `./dev verify-leaf-eligible TIER=pilot|weak|strong`.

| tier | brief | instructions | sync points | loops | other |
|---|---|---|---|---|---|
| pilot (weak, until MF1) | `decompile-one-function.md` | at most 12 | 0 | none | one base address register, executed by a movie, not a stub |
| weak (after MF1-MF6 and a clean pilot) | `decompile-one-function.md` | at most 30 | at most 2 | one `dbf` with a proven count | |
| strong | `decompile-cluster.md` | at most 80 | at most 8 | as the brief | |

Placeholders are written `<LIKE-THIS>` and must be replaced before use.
