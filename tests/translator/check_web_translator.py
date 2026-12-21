#!/usr/bin/env python3
"""check-web-translator: the translator, itself WebAssembly, turns the ROM into the game module.

Runs translator/game-module, built for wasm32-unknown-unknown, in node. From the ROM bytes
alone it must return, byte for byte, the side module the command line tools build through
build/gen (check-web-side-rust runs that module frame for frame against native), import
nothing from the page, hold no run of 32 ROM bytes, and refuse a ROM with one changed byte.

Usage: python3 tests/translator/check_web_translator.py TRANSLATOR MODULE
"""

import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tests" / "web"))
import wasm_abi  # noqa: E402

NAME = "check-web-translator"
ROM = ROOT / "rom" / "ristar.md"
RUNNER = ROOT / "tests" / "web" / "translate_rom.mjs"
RUN_BYTES = 32
# Runs of one repeated byte (padding, zeroed tables) are in every binary.
MIN_DISTINCT = 8


class CheckFailure(Exception):
    pass


def translate(translator, rom, out):
    return subprocess.run(["node", str(RUNNER), str(translator), str(rom), str(out)],
                          capture_output=True, text=True)


def rom_runs_in(rom, data):
    windows = {rom[at:at + RUN_BYTES] for at in range(0, len(rom) - RUN_BYTES + 1, RUN_BYTES)}
    windows = {window for window in windows if len(set(window)) >= MIN_DISTINCT}
    return sum(1 for at in range(len(data) - RUN_BYTES + 1) if data[at:at + RUN_BYTES] in windows)


def check(translator, module, work):
    rom = ROM.read_bytes()
    imports = wasm_abi.read_module(translator)["imports"]
    if imports:
        raise CheckFailure("the translator imports %d symbols" % len(imports))
    shipped = translator.read_bytes()
    runs = rom_runs_in(rom, shipped)
    if runs:
        raise CheckFailure("the translator holds %d runs of ROM bytes" % runs)
    if not rom_runs_in(rom, shipped + rom[0x200:0x200 + 4 * RUN_BYTES]):
        raise CheckFailure("the ROM-bytes scan misses planted ROM bytes")

    out = work / "game.wasm"
    result = translate(translator, ROM, out)
    if result.returncode != 0:
        raise CheckFailure("translation failed: %s" % result.stderr.strip()[-300:])
    if out.read_bytes() != module.read_bytes():
        raise CheckFailure("the module differs from the command line tools' module")
    measured = dict(re.findall(r"(\w+)=([\d.]+)", result.stdout))

    changed = bytearray(rom)
    changed[0x18E] ^= 1
    wrong_rom = work / "wrong.md"
    wrong_rom.write_bytes(changed)
    result = translate(translator, wrong_rom, work / "wrong.wasm")
    if result.returncode != 1 or "not the supported Ristar ROM" not in result.stderr:
        raise CheckFailure("a changed ROM was not refused: exit %d" % result.returncode)
    return len(shipped), measured


def main():
    if len(sys.argv) != 3:
        print("usage: %s TRANSLATOR MODULE" % sys.argv[0])
        return 2
    try:
        with tempfile.TemporaryDirectory(dir=ROOT / "build") as work:
            translator_bytes, measured = check(Path(sys.argv[1]), Path(sys.argv[2]), Path(work))
    except CheckFailure as failure:
        print("FAIL: %s %s" % (NAME, failure))
        return 1
    print("PASS: %s identical=1 refused=1 module_bytes=%s translator_bytes=%d "
          "translate_seconds=%s memory_mb=%s"
          % (NAME, measured["module_bytes"], translator_bytes, measured["translate_seconds"],
             measured["memory_mb"]))
    return 0


if __name__ == "__main__":
    sys.exit(main())
