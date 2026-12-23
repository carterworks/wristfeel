# Ristar (Sega Genesis) as a native program

**Play it in your browser: <https://carterworks.github.io/wristfeel/>**

Bring your own ROM of Ristar (USA, Europe) and drop it on the page. Your browser translates it into a
program and runs that. The ROM is never uploaded, and nothing in this repository or on the page is taken from it.

The game's machine code is translated ahead of time to C (natively) or WebAssembly (in the browser); there
is no emulator. Translated functions are being replaced one by one with readable Blood in `src/game/hand/`,
each checked against the original.

## Play it natively

On Linux, `build/ristar-linux-x86_64.tar.gz` holds the finished game without its ROM; `./dev linux-download` makes
it. Unpack it, open `Ristar` and choose your own dump. It needs glibc 2.34 or newer (Ubuntu 22.04, Debian 12,
Fedora 35) and a graphics driver with Vulkan. Your files are in `~/.local/share/ristar/`.

From the source, you need Nix with flakes, and your dump at `rom/ristar.md` (its SHA-1 is in `rom/SHA1SUMS`):

```
./play
```

The keyboard and any controller SDL knows work; `./play` prints the bindings. Each run records its inputs in
`local/sessions/`, or for the download in `sessions/` with your files; if the game stops, the `.movie` and `.trap`
files there reproduce it.

## Work on it

`AGENTS.md` has the commands and the rules.

## Licence

GPL-3.0-or-later, except as `THIRD_PARTY.md` says. This is a fan project, not affiliated with or endorsed by
Sega. Ristar, its ROM and anything translated from it, which the Linux download holds, belong to Sega and are not
part of this repository.
