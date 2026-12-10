"""Disassemble ROM addresses with the project's own decoder (tools/m68k/decode.py)."""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "..", "tools"))
from m68k import decode as dec  # noqa: E402


def load_rom(path):
    with open(path, "rb") as f:
        return f.read()


def text(rom, addr):
    insn = dec.decode(rom, addr)
    return insn, dec.format_insn(insn) if hasattr(dec, "format_insn") else str(insn.op)


if __name__ == "__main__":
    rom = load_rom(sys.argv[1])
    addr = int(sys.argv[2], 16)
    n = int(sys.argv[3]) if len(sys.argv) > 3 else 10
    for _ in range(n):
        insn, s = text(rom, addr)
        print(f"{addr:06X} {s}")
        addr += insn.length
