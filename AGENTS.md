# Ristar as a native program

Rust is the only compiled language we write; the C still here is being ported, so add none.

`translator/` (Rust) turns the ROM into C, or into WebAssembly in the browser, using the code addresses
listed in `db/`. `src/platform` is the console's hardware and the headers of the translated C, `src/window` the SDL window.
`src/desktop` and `src/headless` are the programs with and without it, `src/decomp-*` the same in the decompiled build;
each is the one Rust library its program links.
`src/game/hand/` holds the readable functions that replace translated ones in the decompiled build, in Rust, or in C
until they are ported; `src/game/replacements.txt` lists them.
`tools/` is the developers' program, `ristar-dev`: one subcommand per script.

## Commands

Everything runs through `./dev`, which supplies the toolchain: `./dev TARGET`, or `./dev -- COMMAND`.

- `./play`: build and play. `./dev web-serve`: the same in a browser.
- `./dev test`: every check. Run it before a merge.
- `./dev test-movies ALL=1 JOBS=8`: the long movies too, in about 11 minutes. Run nothing that plays in real time beside it.
- `./dev lint`: style and size limits only, in seconds. `./dev format` fixes the layout.
- `./dev next`: functions that can be decompiled now, easiest first.
- `./dev verify`: check the hand-written functions you changed against the original (`FN="ADDR ..."` picks them).
- `./dev sync-points FN=ADDR`: where a hand-written function must allow interrupts.

To decompile a function: write it in `src/game/hand/fn_ADDR.rs`, under its name in `db/names/functions.txt`, add
`ADDR rust_ADDR sync=...` to `src/game/replacements.txt`, then `./dev verify` and `./dev test-movies`.

When the game stops at a trap, a jump target is missing from `db/`:
`./dev trap-to-db REPORT=FILE.trap` adds it. Never work around a trap in code.

## Rules

- This repository is public. Never commit or print the ROM, `build/gen*`, memory dumps or disassembly listings.
  Addresses, names and notes about them are fine.
- Nothing in the game interprets ROM or RAM bytes as instructions at run time.
- Never copy emulator source into `src/`.
- Never weaken or dodge a check to get it to pass: no comment that silences it, no raised limit in
  `tools/src/limits.rs`. Only the owner changes those.
- One change is one short branch off `main` and one pull request. Once it is merged, delete its branch and worktree.
  There is no second long-lived branch.
- Replace, don't add beside: the old way goes in the same pull request as the new one.
- A new test or tool must catch what no existing one does. `./dev test` stays under ten minutes.
- `local/` holds the owner's recordings. Nothing deletes them.
- No comments except to say why. No other documentation: put it in names, types and checks.
