# AGENTS.md - rules for every agent working in this repository

This project turns the Sega Genesis game Ristar (Motorola 68000 + Z80) into a native program:
1. static translation: the game's machine code is translated ahead of time to C and compiled with clang;
2. decompilation: translated functions are replaced one by one with readable hand-written C, each verified against the translated version.
Read docs/DESIGN.md for the architecture and docs/STATUS.md for the current state.

## Two worlds - never mix them
- GAME = `src/` + generated C in `build/gen/`. Native code only. Binaries: `build/ristar` (SDL), `build/ristar-headless` and `build/ristar-trace` (the game with an instruction trace hook, used by `./dev trace-compare`). The decompiled build (`build/ristar-decomp`, `build/ristar-decomp-headless`, `build/ristar-decomp-trace`, `build/ristar-decomp-trace-defer`; built by `./dev decomp`) is also GAME and holds the accepted hand-written functions; the exact binaries above do not.
- ORACLE = `oracle/`. A reference emulator and a 68000 core used ONLY by tests and tools. Never linked into the game, never included from `src/`. `./dev check-game-objects` fails the build if the game links any oracle object.
A task works on one world or the other. Never move or copy code between them.

## Hard rules
1. Never commit the ROM or anything copied from it (graphics, level data, sound data, whole-routine disassembly listings). `rom/` and `build/` are gitignored and stay that way. Addresses, names and notes about the ROM are fine.
2. Run every tool through `./dev`: `./dev <make target>` or `./dev -- <command>`. There is no compiler outside the dev shell. Never install anything. Python packages and environments are managed only with `uv` from the dev shell (`uv venv`, `uv pip`, `uv run`, `uv tool`), never `pip`, `virtualenv`, `python -m venv` or `pipx`; a `.venv` lives in the checkout and is gitignored.
3. Edit only the files your task lists as yours. Never edit check scripts, tests, Makefiles or docs unless your task says so.
4. Never run `git add`, `git commit`, `git checkout`, `git stash`, `git reset`, `git push`. Only the integrator task touches git.
5. No interpreter in the game: never write a fetch-decode-execute loop over ROM or RAM bytes in `src/`. Game code is translated ahead of time by the Python tools in `tools/`.
6. Say "translation" / "static translation" / "decompilation" for the game. The word "emulator" is only for the oracle.
7. Style (C and Python): no comments unless they explain WHY (a gotcha, constraint or workaround). Use clear names instead of comments. Rust follows the section "Rust code" below.
8. Every task ends with its check command printing a last line starting with `PASS:`. Report real output. If you cannot get PASS, say so and show the failing output. Never weaken, skip or special-case a check to make it pass.
9. Only the integrator pushes, to the owner's repository `carterworks/wristfeel` (remote `origin`). It is public: whatever is pushed, on any branch, is published for good. There are two trunks: `main` is the finished port (the exact build) and `develop` is where the decompilation continues. Work happens on short-lived branches off a trunk; a branch is pushed so that it can be merged into its trunk through a pull request, and `develop` is rebased onto `main` when `main` moves. The one build product published is the web page, `build/site`, by `.github/workflows/site.yml` from `main`: `./dev check-web-site` proves on the integrator's machine that it holds nothing from the ROM, which is never in CI. Nothing else is pushed or uploaded anywhere, and no other remote is added.
10. CPU and memory are shared by every agent on this machine and scheduled by `./dev`: a heavy command holds a share of one machine-wide pool (10 CPU slots, a 6 GB budget; each target's share is its line in `tests/infra/checks.txt`) for as long as it runs, so commands from different checkouts run side by side while they fit and wait while they do not. Compiles use at most `-j4`. A tool that runs independent work in parallel does it through `tools/run_jobs.py`, whose jobs take shares of the same pool; never start a pool of your own.
11. Licence wall: whoever reads the reference emulator's source (`$GPGX_SRC`, or third-party code under `oracle/`) writes specifications and tests only, never code under `src/`. A task that edits `src/platform` never reads that source; it works from `docs/hw/*.md`.
12. Shared build tree: `build/` belongs to all agents. Do not run `./dev translate`, `./dev build` or `./dev clean` unless your task says so. If a build fails in a file that is not yours, wait and retry; never edit it. `build/` is disposable by definition: `./dev clean` removes the compiled and generated products listed in mk/clean.mk and `./dev clean-cache` the derived caches; anything that must survive a clean does not live there (the owner's data and worker deliveries live under `local/`, which no target touches).
13. A trap (`TRAP pc=...`) is the correct result for missing knowledge. Never work around one; fix the analysis database or write the missing piece.
14. No system-wide side effects outside the repository and its worktrees: never create input devices (uinput, virtual controllers visible to other programs), never read or write under the owner's home directory outside the repository unless the task lists the path, never leave a process running after the task ends, never open a window on the owner's desktop unless the task says so. If a diagnosis needs something outside, describe it in the report and ask first.
15. Never paste the content of generated files (`build/gen/**`), ROM dumps, hexdumps or memory dumps into a log, a report, a delivery note, a review or any other file that is tracked or may become tracked. Cite the path and the line numbers instead. A transcript that printed such content is cut before it is saved. (Two tracked files have carried ROM-derived content this way; the landing gate's ROM-data rule and `./dev rom-scan-tree` look for it, but the rule is not to write it.)
16. Never reshape code to get past a check: no line is ever reformatted, split over several lines, renamed or moved so that a scanner or a check stops matching it. When a check flags something that is harmless, the fix is in the open: an exact entry in that check naming the file and the exact line, with one sentence saying why it is harmless, reviewed like any change to a check. A change whose effect is that a scanner stops matching is evasion, even when it is tidy.
17. Every test suite has a 300 s budget on a quiet machine, `./dev test-fast` 120 s; each prints its time and fails with `FAIL: <suite> budget <seconds> > <limit>`. A new check gets a line in `tests/infra/checks.txt` that states its suite and its measured cost (wall and CPU seconds, peak memory); a check that would push its suite over the 300 s budget is split by area, never trimmed, and if it still does not fit it is made parallel, cached, sampled or stamped (docs/notes/test_speed.md), never left to grow. The whole corpus, every frame of every movie in both configurations (`./dev suites-record WHOLE_CORPUS=1`), gates every landing: it is part of the entry-condition run and must be green on the assembled tree before main moves. It may be skipped only when every path the pass changes is a document (`docs/`, `*.md`) or a test of another component (under `tests/`, but not `tests/ref_pictures/` and not `tests/infra/`); the landing line then says `whole_corpus=not_run` in those words. A pass that changes anything under `src/`, `tools/`, `db/`, `mk/`, `oracle/`, `movies/`, `tests/ref_pictures/`, `tests/infra/` or the build configuration (`Makefile`, `dev`, `flake.nix`, `flake.lock`) never skips it. `./dev soak` keeps its background run as well; no acceptance rests on soak. A pass that changes anything under `src/game/hand/` or the hand-comparison tools also runs `HAND_CORPUS=1`.

## Rust code
The owner's Rust guidelines (minimaxir's agent guidelines for Rust), adapted to this project. They apply to everything under `translator/` and any later Rust crate. GUI work uses Rune (github.com/anomalyco/rune) in place of the guidelines' web front-end rules.

Performance and scope
- Code is fully optimized: the best big-O in time and memory, parallel (`rayon`) or SIMD where it pays, no code beyond what the task needs, no duplication.
- Use a crate when it is small, well maintained and saves a meaningful amount of code at full speed; record it in `Cargo.toml` with a version constraint. Preferred: `serde`/`serde_json` for JSON, `thiserror` for library error types, `anyhow` for binaries, `rayon` for CPU-bound parallelism, `indicatif` for progress bars in binaries. A crate used by a library must also build for `wasm32-unknown-unknown`.
- Parallel work stays inside the machine pool (rule 10): a Rust program never uses more threads than its command's share (`RAYON_NUM_THREADS`, at most 4 unless its `tests/infra/checks.txt` line says more), and its output is the same for any thread count.
- Libraries are pure: bytes and text in, bytes and text out; only binaries touch files, the clock, the environment or the process. Output order never depends on hash order.

Style
- `rustfmt` (4 spaces, 100 columns) and `clippy` with `-D warnings` (in the check, not `#![deny(warnings)]` in source); idiomatic Rust and the Rust API Guidelines; snake_case, PascalCase, SCREAMING_SNAKE_CASE. No emoji or emoji-like symbols.
- Every public function, type and method has a doc comment saying what it does, its parameters, what it returns and its errors, with an example for complex ones. Other comments only explain WHY, at the density of good open-source Rust; never tautological, never about these instructions or the prompt.
- Imports grouped std, external crates, local; no wildcard imports except preludes and `use super::*` in tests.

Types and errors
- Use the type system to rule out bugs: enums over strings, newtypes for different meanings of one primitive, `Option` over sentinels. Match exhaustively; avoid `_` catch-alls where the cases can be listed.
- Never `.unwrap()` outside tests; `.expect("why this cannot fail")` only for real invariants. Fallible operations return `Result` with `thiserror` error types in libraries and `anyhow` with `.context()` in binaries; propagate with `?`.
- Derive `Debug`, `Clone`, `PartialEq` where they make sense, `Default` where a sensible default exists. Fields private by default with accessors; plain data records that mirror a Python type field for field (`Insn`, `EA`) may keep public fields, because the Python binding exposes them that way.
- Functions do one thing, borrow rather than own, take at most 5 parameters (a config struct beyond that), return early. Iterators and `enumerate()` over manual loops where clearer; `if let`/`while let` for one pattern; `format!` for formatting. Clone explicitly; no hidden clones in closures. Avoid needless allocation: `&str` over `String`, `Cow` when ownership is conditional, `Vec::with_capacity` when the size is known. `Arc`/`Rc` only when borrowing will not do. No `unsafe` unless unavoidable, with its safety invariant written down.
- Binaries report errors with `log::error!`/`tracing::error!`, not `println!`, except where they must reproduce a Python tool's exact output, which is the contract.

Tests
- Unit tests for every new function and type, `#[test]` in `#[cfg(test)]` modules, Arrange-Act-Assert; external things (files, processes) are mocked. No commented-out tests or code, no `dbg!` or debug prints.
- Benchmarks run in release, one at a time, without extra `RUSTFLAGS`, with `criterion` where available, never gamed; results are printed and reported as a Markdown table, not written to files (a check's measured cost still goes in `tests/infra/checks.txt`, rule 17).

Python bindings (PyO3/`maturin`)
- Python 3.11 or later; `uv` and `maturin` come from the dev shell, `uv` makes a `.venv` (gitignored) and `maturin` runs inside it; rebuild the package after every Rust change. The binding's own Python code has type hints on every signature, no `Any` unless unavoidable, `T | None` for nullable, single-purpose functions with at most 5 parameters, no mutable default arguments, and passes `mypy`.

Before a Rust change is handed over: `cargo test`, `cargo build` with no warnings, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, and `cargo doc` clean; every public item documented; the Python package and the WebAssembly package rebuilt if they exist and the change reaches them.

## How work is organised
- A worker owns one component or one cluster end to end (decisions, code, tests, its check); file ownership between workers is disjoint, and a change needed in another worker's files is reported, not made.
- A task's final line lists every file the task touched; the reader checks that list against the delivered patch, and a file outside the task's own files is reported under its own heading, never passed over.
- Every task ends in a check whose last line is `PASS: ...` or `FAIL: ...`.
- Acceptance rests on the integrator re-running that check, never on the worker's report.
- Review is done by a fresh agent that did not write the code, at component boundaries.
- Only the integrator touches git.
- Machine resources are scheduled, not reserved by hand: `./dev` admits heavy commands from every checkout through one pool (rule 10). Within one checkout, commands that write its build tree still run one at a time (the heavy lock).

## Commands
- `./dev build`              build the game (needs rom/ristar.md)
- `./dev oracle`             build the test oracles
- `./dev test-fast`          the quick checks of every component, under 2 minutes: run it after every change
- `./dev test-<suite>`       one component's checks, the developer's loop, 300 s each: `translate`, `translator`, `translate-surface`, `platform`, `exact`, `exact-smoke-menu`, `exact-smoke-round1`, `exact-smoke-round2-held`, `exact-smoke-round2-held-late`, `exact-smoke-round2-sound`, `exact-other`, `exact-hand`, `play`, `play-input`, `play-timeline`, `play-session`, `play-audio`, `decomp`, `decomp-hand`, `repro`, `web`, `web-module`, `web-emit`, `fast`, `pictures` (the core parts and the sample are in the `exact` and `exact-smoke-*` suites; `pictures` is the core-selection check and replays no frame); which suite covers what you touched: docs/notes/test_speed.md
- `./dev test`               every suite but the `test-web*` ones and test-pictures at once, the developer's loop, no total budget (each `test-<suite>` keeps its 300 s budget; the measured `./dev test` time is in the run of record; `FULL=1` ignores the stamps of unchanged checks); ends with a per-check time table. Stamps and `executed=`/`listed=`: docs/notes/test_speed.md section 9, "A PASS line never comes from work that did not run"
- `./dev suites-record [WHOLE_CORPUS=1] [HAND_CORPUS=1]`  the run of record: every suite but soak, then the whole corpus when `WHOLE_CORPUS=1` and the hand corpus when `HAND_CORPUS=1`; docs/notes/test_speed.md. `./dev soak`  the whole movie corpus, long and optional: started in the background at landing, no acceptance rests on soak
- `./dev landing-record`  the record with both corpora forced on for a landing manifest: same code path and table as `./dev suites-record WHOLE_CORPUS=1 HAND_CORPUS=1`, and its last line is the record line with `landing-record` in place of `suites-record`.
- `./dev clean` / `./dev clean-cache`  remove build products / derived caches (mk/clean.mk); nothing else under build/ and nothing under local/
- `./dev worklist-summary`   hand-decompilation progress: functions and bytes done, replacements outside the image, claims
- `./dev worklist-next`      the next functions to decompile, easiest first
- `./dev -- <cmd>`           run any command inside the dev shell
- `SERIAL=1` runs every parallel runner one job at a time (same output); `REFRESH=1` ignores the reference-capture cache.
- Every check target prints `PASS: <name>` or `FAIL: <name> <reason>` as its last line and exits 0 or 1.
<!-- END OF AGENTS -->
