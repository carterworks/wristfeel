#!/usr/bin/env python3
"""check-web-site: the folder to host holds nothing from the ROM and nothing unexpected.

Every file of build/site is one the build names, none holds a run of 32 ROM bytes or the
builder's home directory, and the platform module still asks for the game (GOT imports),
so no translated code is linked in.

Usage: python3 tests/web/check_web_site.py SITE
"""

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tests" / "translator"))
sys.path.insert(0, str(ROOT / "tests" / "web"))
import wasm_abi  # noqa: E402
from check_web_translator import RUN_BYTES, rom_runs_in  # noqa: E402

NAME = "check-web-site"
FILES = {"index.html", "style.css", "shared.js", "main.js", "worker.js",
         "audio.js", "isolate.js", "version.js", "licenses.txt",
         "ristar-web.js", "ristar-web.wasm", "ristar-translator.wasm"}
GAME_SYMBOLS = {"m68k_functab", "m68k_functab_len", "z80_driver_image"}


def problems_of(site, rom):
    found = {path.relative_to(site).as_posix() for path in site.rglob("*") if path.is_file()}
    for name in sorted(found - FILES):
        yield "unexpected file %s" % name
    for name in sorted(FILES - found):
        yield "missing file %s" % name
    for name in sorted(found & FILES):
        runs = rom_runs_in(rom, (site / name).read_bytes())
        if runs:
            yield "%s holds %d runs of ROM bytes" % (name, runs)
        if str(Path.home()).encode() in (site / name).read_bytes():
            yield "%s holds the path of the builder's home directory" % name
    if "ristar-web.wasm" in found:
        imports = {name for module, name, _, _ in
                   wasm_abi.read_module(site / "ristar-web.wasm")["imports"] if module == "GOT.mem"}
        for symbol in sorted(GAME_SYMBOLS - imports):
            yield "ristar-web.wasm does not import %s: is the game linked in?" % symbol


def main():
    if len(sys.argv) != 2:
        print("usage: %s SITE" % sys.argv[0])
        return 2
    site = Path(sys.argv[1])
    rom = (ROOT / "rom" / "ristar.md").read_bytes()
    if not rom_runs_in(rom, rom[0x200:0x200 + 4 * RUN_BYTES]):
        print("FAIL: %s the ROM-bytes scan misses planted ROM bytes" % NAME)
        return 1
    problems = list(problems_of(site, rom))
    if problems:
        for problem in problems:
            print("error: %s" % problem)
        print("FAIL: %s %s" % (NAME, problems[0]))
        return 1
    size = sum((site / name).stat().st_size for name in FILES)
    print("PASS: %s files=%d bytes=%d rom_runs=0" % (NAME, len(FILES), size))
    return 0


if __name__ == "__main__":
    sys.exit(main())
