# Ristar as a native program

Blood (https://github.com/anomalyco/blood) is the only compiled language we write: every line of C is generated, so add none.
Before you write any, read `skills/blood/SKILL.md` in Blood's repository, or run `./dev -- blood guide`.

There are two Blood workspaces. In `tools/`, `translator` turns the ROM into the statements of `code`, which writes them
as C, or as WebAssembly in the browser (`translator_web`), using the code addresses listed in `db/`; `dev` is the developers' program, `ristar-dev`, with one subcommand
per script; `compare` runs a hand-written function beside the original.
In `src/`, `platform` is the console's hardware, `native` what every program outside a browser shares, `window` the SDL
window. `desktop` and `headless` are the programs with and without it, `decomp_*` the same in the decompiled build,
`web` the game's worker in a page. `launcher` is the interface that takes a ROM to the game, in Blood's `pkg/ui`;
`launcher_desktop` is the program that the download opens, `launcher_web` draws it on the page.
`player` knows where a player's own files are.
`src/game/hand/` holds the readable functions that replace translated ones in the decompiled build;
`src/game/replacements.txt` lists them. They are in the same namespace as the console, `game`.

## Commands

Everything runs through `./dev`, which supplies the toolchain: `./dev TARGET`, or `./dev -- COMMAND`.

- `./play`: build and play. `./dev web-serve`: the same in a browser.
- `./dev linux-download`: what players get, with the game built in it. Only the owner publishes it.
- `./dev test`: every check. Run it before a merge.
- `./dev test-movies ALL=1 JOBS=8`: the long movies too, in about 11 minutes. Run nothing that plays in real time beside it.
- `./dev lint`: types, style and size limits only, in seconds. Blood has no formatter: write as the file around you does.
- `./dev next`: functions that can be decompiled now, easiest first.
- `./dev verify`: check the hand-written functions you changed against the original (`FN="ADDR ..."` picks them).
- `./dev sync-points FN=ADDR`: where a hand-written function must allow interrupts.

To decompile a function: name it in `db/names/functions.txt`, then `./dev draft FN="ADDR ..."` writes a working
`src/game/hand/fn_ADDR.blood` and its line in `src/game/replacements.txt`. Give everything it calls `unnamed` a name,
make it say what the function is for, then `./dev verify` and `./dev test-movies`. What it refuses, write by hand.

A function that always returns to its caller can take parameters and give results instead of using registers, as
`player_velocity_from_ground_speed` does: it calls others as `call.NAME(mut m, ...)?`, and it and what it calls have
their lines in `src/game/signatures.txt`. `./dev -- build/ristar-dev signatures PART` prints them for the names with PART.

When the game stops at a trap, `db/` lacks a jump target, or `db/impossible.txt` rules out a branch that the game takes:
`./dev trap-to-db REPORT=FILE.trap` corrects it. When it reached a port that `db/ports.txt` does not list, add the
instruction there and draft its function again. Never work around a trap in code.

## Rules

- This repository is public. Never commit or print the ROM, `build/gen*`, memory dumps or disassembly listings.
  Addresses, names and notes about them are fine.
- Nothing in the game interprets ROM or RAM bytes as instructions at run time.
- Never copy emulator source into `src/`.
- Never weaken or dodge a check to get it to pass: no comment that silences it, no raised limit in
  `tools/dev/limits.blood`. Only the owner changes those.
- One change is one short branch off `main` and one pull request. Once it is merged, delete its branch and worktree.
  There is no second long-lived branch.
- Replace, don't add beside: the old way goes in the same pull request as the new one.
- A new test or tool must catch what no existing one does. `./dev test` stays under ten minutes.
- `local/` holds the owner's recordings. Nothing deletes them.
- No comments except to say why. No other documentation: put it in names, types and checks.
