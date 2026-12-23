# Ristar (Sega Genesis) as a native program

**Play it in your browser: <https://carterworks.github.io/wristfeel/>**

Bring your own ROM of Ristar (USA, Europe) and drop it on the page. Your browser translates it into a
program and runs that. The ROM is never uploaded, and nothing in this repository or on the page is taken from it.

The game's machine code is translated ahead of time to C (natively) or WebAssembly (in the browser); there
is no emulator. Translated functions are being replaced one by one with readable Blood in `src/game/hand/`,
each checked against the original.

## Play it natively

You need Nix with flakes, and your own dump (its SHA-1 is in `rom/SHA1SUMS`).

```
./play
```

The first time, a window asks for the ROM, builds the game from it and starts it. With a copy already at
`rom/ristar.md`, `./play` builds without asking.

The keyboard and any controller SDL knows work; `./play` prints the bindings. Each run records its inputs in
`local/sessions/`; if the game stops, the `.movie` and `.trap` files there reproduce it.

## Work on it

`AGENTS.md` has the commands and the rules.

## Licence

GPL-3.0-or-later, except as `THIRD_PARTY.md` says. This is a fan project, not affiliated with or endorsed by
Sega. Ristar, its ROM and anything translated from it belong to Sega and are not part of this repository.
